import { useCallback, useMemo } from "react";
import { PaneTabs, type EditorTab, type TabArea } from "./PaneTabs";
import { DocumentStatusBar } from "./DocumentStatusBar";
import { LargeDocument } from "../large-document/LargeDocument";
import { largeFileKey } from "../../app/store/internals";
import { selectActiveRefusals } from "../../app/store/notUtf8";
import { WELCOME_NOTE_CONTENT, WELCOME_NOTE_NAME } from "./welcomeNote";
import { WorkspaceWelcome } from "../workspace/WorkspaceWelcome";
import { MAC_TRAFFIC_LIGHTS_INSET } from "../workspace/WorkspaceSidebar";
import { useWorkspaceActions } from "../workspace/useWorkspaceActions";
import { useConfirm } from "../dialogs/ConfirmProvider";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { useUiStore } from "../../app/store/uiStore";
import { useHarnessStore } from "../../app/store/harnessStore";
import {
  selectActiveWorkspace,
  selectFocusedWorkspace,
  selectLooseWorkspace,
} from "../../app/store/activeWorkspace";
import { isActiveFilePresent, resolveOpenTabs } from "../../app/workspace/tabs";
import { isStuck } from "../../lib/workspace/unsavedBuffers";
import { flushActiveEditor } from "../../lib/editor/editorFlush";
import { useWindowDrag } from "../../lib/runtime/useWindowDrag";
import { ActiveDocument } from "./ActiveDocument";
import { PerfProfiler } from "../../lib/perf/PerfProfiler";


/**
 * The editor region — a LAYOUT SHELL: the tab strip, the editor body (which
 * file state to show), and the status bar. It subscribes only to STRUCTURAL
 * facts (which file is open, whether it exists, how many files the workspace
 * has) — never the active file's content — so a keystroke re-renders the leaves
 * that own content ({@link ActiveDocument}, {@link DocumentStatusBar}) and not
 * this shell, the tabs, the sidebar, or chat. Rendered by AppShell only when
 * `editorOpen`.
 */
/** The starter the empty-state "Ask the assistant" sends: a first-note demo, so
 * the button drafts a note rather than opening an empty chat. */
const FIRST_NOTE_PROMPT =
  "Create my first note — a short Hello World that shows what Compose can do.";

export function EditorRegion() {
  // The editor surface follows the FOCUSED container — the loose
  // pseudo-workspace while an external file is showing.
  const focusedArea = useWorkspaceStore((state) => state.focusedArea);
  const activeFilePath = useWorkspaceStore(
    (state) => selectFocusedWorkspace(state)?.activeFilePath ?? "",
  );
  // Whether the active file should render its document (vs still loading, vs no
  // file open). True when it's an open tab / has a loaded buffer / is in the
  // scan — so a transient scan miss on a large vault can't blank an open
  // document. A boolean — stable across a save's mtime/size churn on the entry.
  const activeFileExists = useWorkspaceStore((state) => {
    const workspace = selectFocusedWorkspace(state);
    return workspace ? isActiveFilePresent(workspace) : false;
  });
  // A file too large to read whole has no buffer; it is shown a window at a
  // time by its own screen.
  const activeFileIsLarge = useWorkspaceStore((state) => {
    const workspace = selectFocusedWorkspace(state);
    return Boolean(workspace?.activeFilePath) && state.largeFiles[largeFileKey(workspace!.id, workspace!.activeFilePath)] !== undefined;
  });
  // Shown converted and read-only, so it has no mode, properties or unsaved state.
  const activeFileIsNotUtf8 = useWorkspaceStore((state) => selectActiveRefusals(state) > 0);
  const fileCount = useWorkspaceStore((state) => selectActiveWorkspace(state)?.files.length ?? 0);
  // The first scan hasn't landed yet (idle/loading) — render blank, not the
  // empty-folder card, so a fresh open doesn't flash "empty" before its files
  // (and the auto-opened note) arrive. The scan runs concurrently with the file
  // read, so this is near-instant — a loader would only flash.
  const scanPending = useWorkspaceStore((state) => {
    const scanState = selectActiveWorkspace(state)?.scanState;
    return scanState === "idle" || scanState === "loading";
  });
  // Open paths (workspace + loose) as one string KEY — stable across
  // edits/saves so the memoised PaneTabs re-renders only when a tab
  // opens/closes (dirty is read per-tab by TabDirtyDot).
  const openTabsKey = useWorkspaceStore((state) => {
    const workspacePaths = selectActiveWorkspace(state)?.openFilePaths.join("\n") ?? "";
    const loosePaths = selectLooseWorkspace(state)?.openFilePaths.join("\n") ?? "";
    return `${workspacePaths}\u0000${loosePaths}`;
  });

  const closeFileTab = useWorkspaceStore((state) => state.closeFileTab);
  const closeLooseTab = useWorkspaceStore((state) => state.closeLooseTab);
  const reorderTab = useWorkspaceStore((state) => state.reorderTab);
  const reorderLooseTab = useWorkspaceStore((state) => state.reorderLooseTab);
  const createNote = useWorkspaceStore((state) => state.createNote);
  const selectFile = useWorkspaceStore((state) => state.selectFile);
  const selectLooseFile = useWorkspaceStore((state) => state.selectLooseFile);
  const setChatPrompt = useWorkspaceStore((state) => state.setChatPrompt);
  const sendChatPrompt = useWorkspaceStore((state) => state.sendChatPrompt);
  const chatOpen = useUiStore((state) => state.chatOpen);
  const toggleChat = useUiStore((state) => state.toggleChat);
  const sidebarCollapsed = useUiStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useUiStore((state) => state.toggleSidebar);
  const focusMode = useUiStore((state) => state.focusMode);
  const onTitlebarMouseDown = useWindowDrag();
  const requestComposerFocus = useUiStore((state) => state.requestComposerFocus);
  const { openFolder, canOpenNativeFolder } = useWorkspaceActions();
  const confirm = useConfirm();

  const openTabs = useMemo<EditorTab[]>(() => {
    const state = useWorkspaceStore.getState();
    const ws = state.activeWorkspace();
    const loose = selectLooseWorkspace(state);
    // One tab per open path — a path whose file is transiently missing from the
    // scan keeps a synthesized entry, so a partial/racing scan never drops a
    // tab (resolveOpenTabs). Only closing the tab removes it. External tabs
    // ride after the workspace's, in their own reorder group.
    return [
      ...(ws ? resolveOpenTabs(ws).map((entry) => ({ entry, area: "workspace" as const })) : []),
      ...(loose ? resolveOpenTabs(loose).map((entry) => ({ entry, area: "loose" as const })) : []),
    ];
    // openTabsKey captures the open paths; getState reads the live entries when
    // those change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openTabsKey]);

  // Stable so the memoised PaneTabs isn't re-rendered by a fresh callback
  // identity on every render.
  const handleSelectTab = useCallback(
    (path: string, area: TabArea) =>
      void (area === "loose" ? selectLooseFile(path) : selectFile(path)),
    [selectFile, selectLooseFile],
  );
  const handleReorderTab = useCallback(
    (fromPath: string, toPath: string, area: TabArea) =>
      area === "loose" ? reorderLooseTab(fromPath, toPath) : reorderTab(fromPath, toPath),
    [reorderTab, reorderLooseTab],
  );
  const handleCloseTab = useCallback(
    (filePath: string, area: TabArea) => {
      // Pull the editor's live content into the buffer first — keystrokes
      // still inside the 500ms editor debounce must reach the dirty check, or
      // closing right after typing skips the confirm and drops them.
      flushActiveEditor();
      const state = useWorkspaceStore.getState();
      const container = area === "loose" ? selectLooseWorkspace(state) : state.activeWorkspace();
      const close = area === "loose" ? closeLooseTab : closeFileTab;
      const buffer = container?.fileContents[filePath];
      // An open note is saved as it closes, unless it cannot be.
      if (!buffer || !isStuck(buffer)) {
        close(filePath);
        return;
      }
      void (async () => {
        const confirmed = await confirm({
          title: "Unsaved changes",
          message: `${filePath} has changes that could not be saved. Close the tab without them?`,
          confirmLabel: "Close without saving",
          danger: true,
        });
        if (confirmed) {
          buffer.note?.discard();
          close(filePath);
        }
      })();
    },
    [closeFileTab, closeLooseTab, confirm],
  );

  // Empty-state "Ask the assistant": open the chat, pre-fill a first-note starter,
  // and SEND it if an agent is ready — so the click drafts a note instead of just
  // opening an empty chat. Not ready → leave it staged to send once an agent is set up.
  const askAssistantToStart = useCallback(() => {
    if (!chatOpen) toggleChat();
    setChatPrompt(FIRST_NOTE_PROMPT);
    const { selectedHarnessId, selectedHarnessReadiness } = useHarnessStore.getState();
    const ready =
      Boolean(selectedHarnessId) && (!selectedHarnessReadiness || selectedHarnessReadiness.ready);
    if (ready) {
      void sendChatPrompt();
    } else {
      requestComposerFocus();
    }
  }, [chatOpen, toggleChat, setChatPrompt, sendChatPrompt, requestComposerFocus]);

  return (
    <main id="main-content" className="editor-region">
      {focusMode ? (
        // Deeper focus: no tabs, no chrome — just a quiet strip that
        // keeps the document clear of the traffic lights and still drags the
        // window. Exits stay discoverable: ⌘⇧D, Esc, and View → Focus Mode.
        <div className="focus-titlebar" data-tauri-drag-region onMouseDown={onTitlebarMouseDown} />
      ) : (
        <PerfProfiler id="tabs">
        <PaneTabs
          files={openTabs}
          activeFilePath={activeFilePath}
          activeArea={focusedArea}
          onSelectFile={handleSelectTab}
          onCloseFile={handleCloseTab}
          onReorderTab={handleReorderTab}
          leadingInsetPx={sidebarCollapsed ? MAC_TRAFFIC_LIGHTS_INSET : 0}
          onShowSidebar={sidebarCollapsed ? toggleSidebar : undefined}
        />
        </PerfProfiler>
      )}
      {activeFileIsLarge ? (
        <LargeDocument />
      ) : activeFileExists ? (
        <PerfProfiler id="document">
          <ActiveDocument />
        </PerfProfiler>
      ) : scanPending ? (
        <div className="editor-body" />
      ) : (
        <div className="editor-body">
          <WorkspaceWelcome
            title={fileCount === 0 ? "Start your first document" : "No note open"}
            lead={
              fileCount === 0
                ? "Create a note, open an existing folder, or ask the assistant to help you begin."
                : "Pick a note from the sidebar, or start a new one."
            }
            newNoteLabel={fileCount === 0 ? "Create a note" : "New note"}
            onOpenFolder={
              fileCount === 0 && canOpenNativeFolder ? () => void openFolder() : undefined
            }
            onNewNote={
              fileCount === 0
                ? () =>
                    void createNote({
                      relativePath: WELCOME_NOTE_NAME,
                      content: WELCOME_NOTE_CONTENT,
                    })
                : () => void createNote()
            }
            onAskAssistant={
              fileCount === 0
                ? askAssistantToStart
                : () => {
                    if (!chatOpen) toggleChat();
                    requestComposerFocus();
                  }
            }
          />
        </div>
      )}
      {activeFileExists && !activeFileIsLarge && !activeFileIsNotUtf8 ? <DocumentStatusBar /> : null}
    </main>
  );
}
