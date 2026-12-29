import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  type ClipboardEvent,
  type KeyboardEvent,
} from "react";
import { Add, Close, Document, Send, StopFilledAlt, WarningAltFilled } from "@carbon/react/icons";

import { hasFile, type ChatFile, type FileProblem } from "../../app/workspace/chatFiles";
import type { WorkspaceContextItem } from "../../app/workspace/types";
import { useUiStore } from "../../app/store/uiStore";
import {
  pastedTextChipLabel,
  shouldSpillChatInput,
} from "../../app/store/chatInputSpill";
import { spillChatInput } from "../../lib/ipc/harnessRunClient";
import type { InstallHint } from "../../lib/ipc/harnessCatalogClient";
import { basename } from "../../lib/workspace/displayPath";
import { ChatComposerFooter } from "./ChatComposerFooter";
import { ChatErrorNotice } from "./ChatErrorNotice";
import { useAutoGrowTextarea } from "./useAutoGrowTextarea";

const PROBLEM_NOTES: Record<FileProblem, string> = {
  missing: "isn't on disk right now — it may be syncing or deleted. It will be sent as a reference.",
  folderNotShown: "is in a folder this window doesn't show. It won't be sent.",
};

/** Whether the chat can be sent right now, with a message to show when it
 * can't (drives the composer's setup notice + the disabled placeholder). */
export interface AssistantReadiness {
  ready: boolean;
  message: string | null;
  /** The first-run agent probe is still running — show a neutral "connecting"
   * state, not the not-ready setup notice (the selection is briefly absent). */
  resolving?: boolean;
}

/**
 * The chat footer: the context chips, the auto-growing prompt textarea,
 * and the send / stop control, plus the setup and run-error notices.
 *
 * Keyboard model (conventional chat UX): **Enter sends**, **Shift+Enter**
 * inserts a newline. A send is suppressed while an IME composition is in
 * flight so committing a character with Enter doesn't fire the prompt.
 */
export function MessageComposer({
  assistantReady,
  canSend,
  contextItems,
  fileProblems,
  openFile,
  harnessName,
  onAddFileContext,
  onHeightChange,
  onOpenSettings,
  installHint,
  onStartOllama,
  startingOllama,
  startOllamaError,
  onPromptChange,
  onRemoveContextItem,
  onRetry,
  onSend,
  onStop,
  prompt,
  runError,
  running,
  tokenLabel,
  workspaceId,
}: {
  assistantReady: AssistantReadiness;
  canSend: boolean;
  contextItems: WorkspaceContextItem[];
  /** The attached files the agent may not get at, by item id. Their chips are
   * marked rather than taken away: the user put them there. */
  fileProblems: Readonly<Record<string, FileProblem>>;
  /** The file the editor shows, offered as a one-click "add this file". */
  openFile: ChatFile | null;
  /** The selected harness's display name, for the friendly error summary. */
  harnessName: string;
  /** Attach a spilled paste as a file context chip. */
  onAddFileContext: (input: { label: string; path: string; origin?: "external"; workspaceId?: string }) => void;
  /** Live composer height (px), reported on mount and every resize so the
   * transcript can reserve matching bottom space and re-pin to bottom. */
  onHeightChange: (height: number) => void;
  onOpenSettings: () => void;
  /** When set, the selected agent needs a one-time install — the not-ready
   *  banner offers an inline "Set up" action (it installs on the bundled npm)
   *  instead of only the Settings link. */
  installHint?: InstallHint | null;
  /** When set, the selected agent is Ollama and its server isn't running — the
   *  not-ready banner offers a one-click "Start Ollama" (launches the app)
   *  instead of just telling the user to start it themselves. */
  onStartOllama?: () => void;
  startingOllama?: boolean;
  startOllamaError?: string | null;
  onPromptChange: (value: string) => void;
  /** Remove a context chip by id (the chip's ✕). */
  onRemoveContextItem: (id: string) => void;
  /** Re-probe harness readiness after a failure (the error banner's Retry). */
  onRetry: () => void;
  onSend: () => void;
  onStop: () => void;
  prompt: string;
  runError: string | null;
  running: boolean;
  /** Cumulative token usage for the conversation, shown above the input. */
  tokenLabel: string | null;
  /** The chat's folder id — the scratch namespace for a spilled paste. */
  workspaceId: string;
}) {
  const textareaRef = useAutoGrowTextarea(prompt);
  const composerRef = useRef<HTMLElement>(null);

  // Keep `onHeightChange` in a ref so the observer below doesn't re-subscribe
  // when the parent passes a fresh callback identity.
  const onHeightChangeRef = useRef(onHeightChange);
  onHeightChangeRef.current = onHeightChange;

  // The composer floats over the transcript: it's absolutely pinned to the
  // panel's bottom edge so a growing textarea moves its TOP edge up (rather
  // than shrinking the message area). The composer's live height is published
  // two ways from the same measurement: as `--chat-composer-block` (the
  // floating undo toast offsets above it) and through `onHeightChange` (the
  // transcript renders a matching end spacer and re-pins to bottom), so the
  // last message can always scroll clear and the messages pass *under* the
  // composer as they scroll.
  useLayoutEffect(() => {
    const element = composerRef.current;
    const panel = element?.closest<HTMLElement>(".chat-panel");
    if (!element || !panel) {
      return;
    }
    const sync = () => {
      const height = element.offsetHeight;
      panel.style.setProperty("--chat-composer-block", `${height}px`);
      onHeightChangeRef.current(height);
    };
    sync();
    const observer = new ResizeObserver(sync);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  // Imperative focus: the store bumps `composerFocusNonce` to ask us to focus
  // the input (e.g. the empty-folder "Ask the assistant" button). We focus on
  // every change *after* mount — the ref to skip the initial value keeps a
  // fresh load from stealing focus into the composer.
  const composerFocusNonce = useUiStore((state) => state.composerFocusNonce);
  const lastFocusNonce = useRef(composerFocusNonce);
  useEffect(() => {
    if (composerFocusNonce === lastFocusNonce.current) {
      return;
    }
    lastFocusNonce.current = composerFocusNonce;
    const element = textareaRef.current;
    if (element && !element.disabled) {
      element.focus();
    }
  }, [composerFocusNonce, textareaRef]);

  function handleKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key !== "Enter" || event.shiftKey) {
      return;
    }
    // Mid-IME-composition Enter commits the candidate; it must not send.
    if (event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) {
      return;
    }
    event.preventDefault();
    if (canSend) {
      onSend();
    }
  }

  // A large paste doesn't belong inline — it would bury the prompt and (for a
  // small model) blow the context window. Spill it to a scratch file and attach
  // that as a context chip instead, so it flows through the budgeted file-context
  // path (read on demand). A normal-sized paste falls through to the default.
  function handlePaste(event: ClipboardEvent<HTMLTextAreaElement>) {
    const pasted = event.clipboardData.getData("text");
    if (!shouldSpillChatInput(pasted)) {
      return;
    }
    event.preventDefault();
    void spillChatInput(workspaceId, pasted)
      .then((path) => onAddFileContext({ label: pastedTextChipLabel(pasted), path }))
      .catch(() => {
        // Spill unavailable (e.g. browser preview): fall back to inserting the
        // text inline rather than silently dropping the user's paste.
        onPromptChange(prompt + pasted);
      });
  }

  const addOpenFile = useCallback(() => {
    if (!openFile) return;
    const { path, workspaceId: folderId } = openFile;
    // An absolute path = an external file: the chip shows its name (the full
    // path stays on the button's tooltip) and is marked so presence and content
    // resolve against the external list.
    onAddFileContext(
      path.startsWith("/")
        ? { label: basename(path), path, origin: "external" }
        : { label: path, path, workspaceId: folderId },
    );
  }, [openFile, onAddFileContext]);

  return (
    <footer className="chat-composer" ref={composerRef}>
      {/* Notices sit at the TOP of the composer — above the context — so a run
          failure or a needs-setup harness reads first and never shifts the
          input or footer. Both render the compact friendly banner (short
          summary + Retry + Details disclosure of the raw text). A not-ready
          harness additionally offers a Set-up link to Settings. */}
      {runError ? (
        <ChatErrorNotice raw={runError} harnessName={harnessName} onRetry={onRetry} />
      ) : null}
      {assistantReady.resolving ? (
        <div className="chat-setup-notice" role="status">
          <span className="chat-setup-notice__text">Setting up your writing AI…</span>
        </div>
      ) : !assistantReady.ready ? (
        onStartOllama ? (
          <div className="chat-setup-notice" role="status">
            <span className="chat-setup-notice__text">
              {startingOllama
                ? "Starting Ollama…"
                : (startOllamaError ?? "Ollama isn't running.")}
            </span>
            <button
              type="button"
              className="chat-setup-notice__action"
              disabled={startingOllama}
              onClick={onStartOllama}
            >
              {startingOllama ? "Starting…" : startOllamaError ? "Try again" : "Start Ollama"}
            </button>
          </div>
        ) : installHint ? (
          <div className="chat-setup-notice" role="status">
            <span className="chat-setup-notice__text">
              {harnessName} isn&rsquo;t installed.
              {installHint.command ? (
                <code className="chat-setup-notice__command">{installHint.command}</code>
              ) : null}
            </span>
            <button type="button" className="chat-setup-notice__action" onClick={onOpenSettings}>
              How to install
            </button>
          </div>
        ) : (
          <ChatErrorNotice
            raw={assistantReady.message ?? ""}
            harnessName={harnessName}
            onRetry={onRetry}
            onOpenSettings={onOpenSettings}
          />
        )
      ) : null}

      <div className="chat-context-row">
        {contextItems.length === 0 ? (
          <span className="chat-context-chip chat-context-chip--empty">No note in context</span>
        ) : (
          contextItems.map((item) => {
            const problem = fileProblems[item.id];
            return (
              <span
                className={problem ? "chat-context-chip chat-context-chip--missing" : "chat-context-chip"}
                key={item.id}
                title={problem ? `${item.label} ${PROBLEM_NOTES[problem]}` : item.label}
              >
                {problem ? <WarningAltFilled size={14} /> : <Document size={14} />}
                <span>{item.kind === "comment" ? "Comment selection" : basename(item.label)}</span>
                <button
                  type="button"
                  className="chat-context-chip__remove"
                  aria-label={`Remove ${item.label}`}
                  disabled={running}
                  onClick={() => onRemoveContextItem(item.id)}
                >
                  <Close size={12} />
                </button>
              </span>
            );
          })
        )}
        {openFile && !hasFile(contextItems, openFile) ? (
          <button
            type="button"
            className="chat-context-add"
            disabled={running}
            title={
              running
                ? "Finish the current response before changing context"
                : `Add ${openFile.path} to the chat context`
            }
            onClick={addOpenFile}
          >
            <Add size={14} />
            Add this file
          </button>
        ) : null}
        {tokenLabel ? <span className="chat-tokens">{tokenLabel}</span> : null}
      </div>

      {/* The textarea and the send/stop control share ONE bordered surface so
          the input reads as a single field, not a textbox island floating on a
          differently-coloured strip. */}
      <div className="chat-input-field">
        <textarea
          ref={textareaRef}
          aria-label="Message your assistant"
          disabled={running || !assistantReady.ready}
          onChange={(event) => onPromptChange(event.target.value)}
          onKeyDown={handleKeyDown}
          onPaste={handlePaste}
          placeholder={
            assistantReady.resolving
              ? "Setting up your writing AI…"
              : assistantReady.ready
                ? "Ask your assistant…"
                : "Assistant unavailable"
          }
          rows={1}
          value={prompt}
        />
        {running ? (
          <button type="button" className="chat-send" aria-label="Stop" onClick={onStop}>
            <StopFilledAlt size={18} />
          </button>
        ) : (
          <button
            type="button"
            className="chat-send"
            aria-label="Send message"
            disabled={!canSend}
            onClick={onSend}
          >
            <Send size={18} />
          </button>
        )}
      </div>

      {/* The compact footer line: assistant + model selectors, token count,
          and the send hint. Switches the harness from chat (like a model
          picker). Hidden in the browser preview (no catalog); disabled
          mid-run. */}
      <ChatComposerFooter disabled={running} />
    </footer>
  );
}
