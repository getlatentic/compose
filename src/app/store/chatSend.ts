import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast, showToast } from "../../features/toast/toastStore";
import { basename } from "../../lib/workspace/displayPath";
import { formatHarnessError } from "../../lib/format/harnessError";
import { useUiStore } from "./uiStore";
import { useHarnessStore } from "./harnessStore";
import {
  activeRunSubscriptions,
  createBatchedRunSetter,
  handleHarnessRunEvent,
  persistedRunBody,
} from "./runEvents";
import {
  appendLlmMessage,
  recordLlmThread,
} from "../../lib/ipc/llmContextClient";
import { appendUserChatMessage, finalizeRun, startRun, type FinalizeRunOptions } from "../workspace/chatRun";
import { createLlmContextSnapshots } from "../workspace/chatContext";
import { fileProblems } from "../workspace/chatFiles";
import { contextInRun, nameInRun, planRun, withFolders } from "../workspace/runFolders";
import type { Workspace } from "../workspace/types";
import { createPromptWithContext } from "../workspace/prompt";
import {
  editGuardFor,
  harnessCapabilitiesOf,
  harnessDisplayName,
  inlinesFileContent,
  harnessExtraArgs,
} from "./harnessConfig";
import {
  errorMessage,
  prefixWorkspaceContext,
  updateWorkspace,
} from "./internals";
import { reviewFeedbackFor, withReviewFeedback } from "../../features/review/reviewFeedback";
import { startReviewRun } from "./reviewRun";
import {
  persistConversation,
} from "./persistence";
import {
  createRunPersister,
} from "./runPersist";
import {
  playCompletionChime,
} from "../../lib/audio/completionChime";
import { harnessCredentialStatus } from "../../lib/ipc/harnessSetupClient";
import { runHarnessStream, subscribeHarnessRun } from "../../lib/ipc/harnessRunClient";
import {
  spillChatInputForPrompt,
} from "./chatInputSpill";
import {
  collectFileContextContent,
} from "./fileContextContent";

/** A context file that is gone (deleted in another app, taken away by a sync)
 *  still goes as a path, which an agent recovers from, but not without a word. */
function warnOfMissingFiles(get: WorkspaceStoreGet, { id, chatThread }: Workspace): void {
  const problems = fileProblems(chatThread.contextItems, id, get());
  const missing = chatThread.contextItems.filter((item) => problems[item.id] === "missing");
  if (missing.length === 0) return;
  const isOne = missing.length === 1;
  showToast({
    kind: "info",
    title: isOne ? "Context file missing" : "Context files missing",
    message: `${missing.map((item) => basename(item.path)).join(", ")} ${isOne ? "isn't" : "aren't"} on disk right now — sent as a reference.`,
  });
}

/**
 * Run a chat-send turn: optimistic user message, credential preflight, then
 * stream the harness reply into the active thread. Extracted from the chat slice
 * (see chatSlice.ts `sendChatPrompt`).
 */
export async function runSendChatPrompt(
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
  options?: { readOnly?: boolean },
): Promise<void> {
  const workspace = get().chatWorkspace();
  if (!workspace) {
    return;
  }
  const thread = workspace.chatThread;
  if (thread.activeRunId || thread.runState === "starting" || thread.runState === "streaming") {
    return;
  }
  const userMessage = thread.prompt.trim();
  if (!userMessage) {
    return;
  }

  // OPTIMISTIC: Render the user message + clear the input + flip
  // the thread into the "starting" runState immediately so the
  // Send button visibly transitions into Stop, AND the
  // re-entrancy guard above catches any double-click that lands
  // before the async IPC checks settle.
  //
  // Previously we only appended the message at this moment.
  // The runState transition happened ~100-300ms later inside
  // `startRun`, during which Send stayed clickable — users
  // double-clicked thinking the first click was ignored, queueing
  // a second copy of their message into the chat.
  const workspaceId = workspace.id;
  set((state) => ({
    workspaces: updateWorkspace(state.workspaces, workspaceId, (item) => ({
      ...item,
      chatThread: {
        ...appendUserChatMessage(item.chatThread, userMessage, null, null),
        runState: "starting" as const,
        runError: null,
      },
    })),
  }));

  // Credential preflight runs only for harnesses Compose manages a
  // key for — driven by capability, not `id === "bob"`. Such a
  // harness can't run without its stored key, so we verify it up
  // front via the generic keychain check and fail fast with a
  // precise message rather than spawn a doomed process. Login-managed
  // CLIs (Claude, Codex) have nothing for Compose to check here — a
  // missing login surfaces as *that harness's* run error, not a
  // misleading "Connect your Bob API key". Same gate as ChatPanel.
  const { selectedHarnessId: harnessId, harnessCatalog } = useHarnessStore.getState();
  // No agent set up yet (first run, nothing ready) — AI is off until one is added.
  if (!harnessId) {
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspace.id, (item) => ({
        ...item,
        chatThread: {
          ...item.chatThread,
          runError: "Set up an AI agent in Settings to start chatting.",
          runState: "error",
        },
      })),
    }));
    return;
  }
  if (harnessCapabilitiesOf(harnessCatalog, harnessId).credentialRequired) {
    const info = harnessCatalog.find((entry) => entry.id === harnessId);
    const status = await harnessCredentialStatus(harnessId).catch(() => ({ configured: false }));
    if (!status.configured) {
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspace.id, (item) => ({
          ...item,
          chatThread: {
            ...item.chatThread,
            runError: `Add your ${info?.displayName ?? harnessId} API key in Settings to use it.`,
            runState: "error",
          },
        })),
      }));
      return;
    }
  }
  const runId = `run-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  // A very large paste is spilled to a scratch file and replaced — in the *sent*
  // prompt only — with a short reference the model reads on demand, so it can't
  // blow a small context window in turn one. The chat-visible message (appended
  // optimistically above) stays the full original text.
  const sentUserMessage = await spillChatInputForPrompt(workspaceId, userMessage);
  const capabilities = harnessCapabilitiesOf(harnessCatalog, harnessId);
  // A read-only send (the "Summarize" / "Key points" suggestions) runs in Ask
  // mode with no edit guard — the harness then refuses any write tool call —
  // so a read-only ask can't write, whatever the global Auto-apply toggle is.
  const allowEdits = options?.readOnly ? false : useHarnessStore.getState().allowEdits;
  const plan = planRun(get(), editGuardFor(capabilities, allowEdits, useHarnessStore.getState().reviewEdits));
  const contextItems = contextInRun(thread.contextItems, plan.folders, workspaceId);
  warnOfMissingFiles(get, workspace);
  // Standalone agents read context files on demand, so they get a PATH
  // REFERENCE — small, current, and cache-stable rather than a snapshot. Models
  // on Compose's own runtime get the CONTENT inlined (budgeted), since a small
  // one may not reliably fetch it. Only that path needs the IO.
  const inlineContext = inlinesFileContent(harnessCatalog, harnessId);
  const fileContextContent = inlineContext
    ? await collectFileContextContent(thread.contextItems, get().workspaces)
    : new Map<string, string>();
  // `thread` is the pre-append snapshot, so `thread.messages` are the
  // *prior* turns — replay them into the prompt for harness-neutral
  // continuity (the agent "remembers" the conversation). Trace excluded.
  // What the writer undid or rejected since the agent's last turn, so it
  // doesn't read its missing edit as its own mistake and make it again.
  const reviewFeedback = reviewFeedbackFor(thread, ({ filePath, workspaceId: folderId = workspaceId }) =>
    nameInRun(plan.folders, workspaceId, { workspaceId: folderId, path: filePath }),
  );
  const promptWithContext = createPromptWithContext(
    withReviewFeedback(sentUserMessage, reviewFeedback),
    contextItems,
    thread.messages,
    fileContextContent,
    inlineContext,
  );

  // Map the thread to a persisted conversation. The id is generated client-side
  // and the row is created by the first `saveConversation` upsert below — there's
  // no separate "create empty row" step that could strand a 0-message "zombie"
  // (hidden from history) if the message-save didn't follow.
  let conversationId = thread.conversationId;
  if (!conversationId) {
    const id = crypto.randomUUID();
    conversationId = id;
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspaceId, (item) => ({
        ...item,
        chatThread: { ...item.chatThread, conversationId: id },
      })),
    }));
  }
  // Awaited so the first message is committed before the run (and before the
  // concurrent LLM-thread write), not racing it fire-and-forget.
  await persistConversation(get, workspaceId);

  // Batched setter — folds all stream-driven state changes for
  // this run into one set() per animation frame. See
  // createBatchedRunSetter for the rationale.
  const batched = createBatchedRunSetter(set, workspaceId);
  const updateThread = batched.updateThread;
  const updateWorkspaceForRun = batched.updateWorkspaceForRun;

  // Throttled incremental saves so a crash mid-stream keeps the partial reply
  // (and the interrupted marker). Pinged on every event; disposed on the
  // terminal event.
  const persister = createRunPersister(get, workspaceId);

  let releaseSubscription: (() => void) | null = null;
  let llmThreadId: string | null = null;
  let completionPersisted = false;
  const finalize = (options: FinalizeRunOptions) => {
    // Flush queued stream events synchronously so persistedRunBody
    // sees every token. Then queue the terminal finalize updater
    // and flush again so it lands in the same tick — no dangling
    // rAF after dispose.
    batched.flushNow();
    const currentThread =
      get().workspaces.find((item) => item.id === workspaceId)?.chatThread ?? null;
    const persisted = currentThread ? persistedRunBody(currentThread, runId, options) : null;
    if (llmThreadId && persisted && !completionPersisted) {
      completionPersisted = true;
      void appendLlmMessage({
        body: persisted.body,
        llmThreadId,
        role: persisted.role,
        workspaceId,
      }).catch((error) => {
        showErrorToast(errorMessage(error, "Could not save the assistant's response"));
      });
    }
    updateThread((current) => finalizeRun(current, runId, options));
    batched.flushNow();
    batched.dispose();
    persister.dispose();
    // Turn settled — persist the final answer (+ its trace + stats), now with
    // `streaming` cleared so the interrupted marker is gone and the history
    // list refreshes.
    void persistConversation(get, workspaceId);
    if (releaseSubscription) {
      releaseSubscription();
      releaseSubscription = null;
      activeRunSubscriptions.delete(runId);
    }
  };

  try {
    const persistedThread = await recordLlmThread({
      contextItems: createLlmContextSnapshots(contextItems),
      prompt: userMessage,
      workspaceId,
    });
    llmThreadId = persistedThread.llmThreadId;

    // User message was already appended optimistically above. We
    // patch the existing message with `llmThreadId` (which was
    // unknown at optimistic-render time) so context-audit tooling
    // can correlate it back to the persisted LLM thread.
    updateThread((current) => {
      const messages = current.messages.map((message, idx) =>
        idx === current.messages.length - 1
        && message.role === "user"
        && message.content === userMessage
        && !message.llmThreadId
          ? { ...message, llmThreadId: llmThreadId ?? undefined }
          : message,
      );
      return startRun({ ...current, messages }, runId, llmThreadId, harnessDisplayName(harnessCatalog, harnessId));
    });

    const tuning = useHarnessStore.getState().harnessOptions[harnessId] ?? {};
    const review = await startReviewRun({
      set,
      get,
      workspace: get().workspaces.find((item) => item.id === workspaceId) ?? workspace,
      runId,
      plan,
      feedback: reviewFeedback,
    });

    releaseSubscription = await subscribeHarnessRun(runId, (event) => {
      persister.noteEvent();
      handleHarnessRunEvent(event, runId, updateWorkspaceForRun, finalize, ({ cancelled }) => {
        if (!cancelled && useUiStore.getState().soundOnComplete) {
          void playCompletionChime();
        }
        review.finished(cancelled);
      });
    });
    activeRunSubscriptions.set(runId, releaseSubscription);

    // Route to the user's selected harness (resolved above, before
    // the preflight). A harness that previews edits (bob) keeps the
    // "plan" mode — the user approves its proposed edits, so the
    // allow-edits toggle is moot. Direct-edit harnesses (claude/codex)
    // map the toggle onto the run mode: allow → "code" (Edit),
    // otherwise "plan" (Ask). Capability-driven, not `id === "bob"`.
    const chatMode = capabilities.previewsEdits ? "plan" : allowEdits ? "code" : "plan";
    // "Currently viewing" follows the EDITOR's focus: an external file's
    // path is already absolute, so no workspace-root join — pointing the agent
    // at the workspace's background active file instead sends it off to read
    // (and answer about) a document the user isn't even looking at.
    const focused = get().focusedWorkspace() ?? workspace;
    const viewing = { workspaceId: focused.id, path: focused.activeFilePath };
    await runHarnessStream({
      approvalMode: "default",
      chatMode,
      contextFilePaths: contextItems.filter((item) => item.kind === "file").map((item) => item.path),
      prompt: withFolders(
        prefixWorkspaceContext(
          promptWithContext,
          focused.kind === "loose" ? undefined : focused.path,
          viewing.path && nameInRun(plan.folders, workspaceId, viewing),
          plan.editGuard,
        ),
        plan.folders,
      ),
      runId,
      workspaceId,
      folders: plan.folders,
      harnessId,
      model: tuning.model,
      effort: tuning.effort,
      maxTurns: tuning.maxTurns,
      editGuard: plan.editGuard,
      sandboxFiles: review.sandboxFiles,
      extraArgs: harnessExtraArgs(harnessId, tuning),
      extraInstructions: useHarnessStore.getState().customInstructions || undefined,
      binaryPath: tuning.binaryPath,
      useConnectors: tuning.useConnectors,
    });
    review.sent();
  } catch (error) {
    const message = formatHarnessError(error);
    const currentThread =
      get().workspaces.find((item) => item.id === workspaceId)?.chatThread ?? null;
    if (currentThread?.activeRunId === runId) {
      finalize({ errorMessage: message });
    } else {
      // The run never started — no streaming events to drain, but
      // still flush + dispose so the error state lands in this tick
      // and the batcher doesn't leak a pending rAF.
      updateThread((current) => ({ ...current, runError: message, runState: "error" }));
      batched.flushNow();
      batched.dispose();
      persister.dispose();
      if (releaseSubscription) {
        releaseSubscription();
        activeRunSubscriptions.delete(runId);
      }
    }
  }
}
