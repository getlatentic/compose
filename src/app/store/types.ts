import type { Frontmatter } from "@latentic/live-markdown";
import type { StoreApi } from "zustand";
import type { ConversationSummary } from "../../lib/ipc/conversationsClient";
import type { ReasoningEffort } from "../../lib/ipc/harnessRunClient";
import type { KeptText } from "../../lib/ipc/liveNotesClient";
import type { FilePlace } from "../workspace/moveBetween";
import type { Workspace, OnboardingState, SourceRange, WorkspaceCommentThread, WorkspaceFileBuffer, WorkspaceFileEntry, WorkspaceFsEvent, WorkspaceListResult } from "../workspace/types";

/**
 * One entry in the unified file+chat navigation history. Either the user was
 * looking at a file (`kind: "file"`, `id` = relative path) or at a chat
 * conversation (`kind: "chat"`, `id` = conversation id). `workspaceId` is
 * captured so a back-step can switch workspaces too if needed.
 */
export interface NavEntry {
  kind: "file" | "chat";
  id: string;
  workspaceId: string;
}

/**
 * Per-harness run tuning the Settings picker exposes. All optional —
 * an unset/empty field means "let the CLI use its own default". Maps to
 * `compose_core::RunTuning`; each adapter honors the subset it supports
 * (claude: model + maxTurns; codex: model + effort).
 */
export interface HarnessRunOptions {
  /** Model id or alias (`--model` / `-m`). Empty → CLI default. */
  model?: string;
  /** Codex reasoning effort. */
  effort?: ReasoningEffort;
  /** Claude max agentic turns. */
  maxTurns?: number;
  /**
   * Permission mode passed to a CLI harness that supports one (Claude Code's
   * `--permission-mode`). Unset → Compose's per-harness default (Claude runs
   * fully headless, so `bypassPermissions`; the edit-review gate is the undo
   * net). Set it to take over: `acceptEdits`, `auto`, `default`, … Threaded to
   * the harness via `extraArgs`, so it's config, never hardcoded.
   */
  permissionMode?: string;
  /**
   * Absolute path to this agent's executable, pinning runs to a specific vetted
   * binary instead of resolving the bare CLI name on PATH (the Runtimes panel's
   * "Set explicit path", for managed/EDR fleets). Threaded to the harness via
   * `RunTuning.binary_path`. Unset/empty → PATH resolution.
   */
  binaryPath?: string;
  /**
   * Let editing chats use the connectors set up in the agent's own config (mail,
   * calendar, …). Unset → only Compose's tools. Read-only chats never get them.
   */
  useConnectors?: boolean;
}

export interface WorkspaceState {
  activeFileBuffer: () => WorkspaceFileBuffer | null;
  activeFileComments: () => WorkspaceCommentThread[];
  activeFileEntry: () => WorkspaceFileEntry | null;
  activeWorkspace: () => Workspace | null;
  /** The folder of the note the user is in, one of {@link folderIds}. */
  activeWorkspaceId: string | null;
  /** The folders this window shows, in the order they were added. */
  folderIds: string[];
  /** The folder the chat on screen is kept in, when the window shows several.
   *  With null it is the active one's. */
  chatFolderId: string | null;
  /** The folder whose chat is on screen. */
  chatWorkspace: () => Workspace | null;
  /**
   * Which container's active file the EDITOR is showing: the active (real)
   * workspace, or the loose pseudo-workspace of external files. The
   * sidebar tree, chat, and workspace switcher always follow the real
   * workspace; only the editor surface (tabs, document, status bar) follows
   * this discriminator.
   */
  focusedArea: "workspace" | "loose";
  /** The container the editor is showing — the loose workspace when an
   *  external file is focused, else {@link activeWorkspace}. */
  focusedWorkspace: () => Workspace | null;
  /** Register an external file (Finder Open-With) and focus it — the OS-open
   *  entry point. Adds to the persisted list, opens its tab, loads the buffer. */
  openLooseFile: (absolutePath: string) => Promise<void>;
  /** Focus an already-listed external file (sidebar row / tab click). */
  selectLooseFile: (absolutePath: string) => Promise<void>;
  closeLooseTab: (absolutePath: string) => void;
  /** Drag-to-reorder within the external tabs. */
  reorderLooseTab: (fromPath: string, toPath: string) => void;
  /** Stop tracking an external file (sidebar ✕). Saves pending edits
   *  best-effort first — the file itself stays on disk untouched. */
  removeLooseFile: (absolutePath: string) => Promise<void>;
  /** Boot hydration of the persisted external-files list + its tabs. */
  hydrateExternalFiles: (list: {
    files: { path: string; addedAtMs: number }[];
    openPaths: string[];
    activePath: string;
  }) => void;
  /** Another window added or removed a file: the list is this now. A tab of a
   *  file that left it closes. */
  outsideFilesChanged: WorkspaceState["hydrateExternalFiles"];
  addWorkspace: (path: string) => string;
  addCommentToActiveFile: (input: {
    body: string;
    range: SourceRange;
    selectedText: string;
  }) => void;
  /** Flip a comment open ↔ resolved (the panel's "done" state). */
  setCommentResolved: (commentId: string, resolved: boolean) => void;
  appendUserChatMessage: (userContent: string, preparedCommand: string | null) => void;
  acceptSuggestedEdit: (suggestionId: string) => void;
  /**
   * Record a decision made in the note's review margin on one change block:
   * `kept` when the change stays in the note, not when it was undone or
   * rejected. The margin has already edited the note itself.
   */
  decideReviewBlock: (reviewId: string, key: string, kept: boolean) => void;
  /**
   * Open the chat panel, push a user message that quotes `selection.text`
   * as context, and stream the reply into the chat thread.
   *
   * Routes through the user's selected harness exactly like
   * `sendChatPrompt`: `runHarnessStream` with `harnessId` (the Rust runner
   * dispatches non-bob ids via `run_via_harness`) + a `subscribeHarnessRun`
   * subscription feeding the normalized events into `handleHarnessRunEvent`.
   * The bob credential/install preflight is gated on
   * `selectedHarnessId === "bob"` — the CLI harnesses authenticate via
   * their own login, so a missing login surfaces as that harness's own
   * run error rather than a "connect Bob" prompt. The run is always
   * `chatMode: "ask"` (read-only — a question about a selection never
   * edits the file), which maps to bob's `--chat-mode ask` and to
   * `RunMode::Ask` for the CLI harnesses.
   */
  askAboutSelectionStream: (
    question: string,
    selection: { range: SourceRange; text: string },
  ) => Promise<void>;
  cancelActiveRun: () => Promise<void>;
  /**
   * Per-window browser-style back/forward navigation across both files and
   * conversations. Each entry remembers what was active (file or chat) at that
   * point in the user's journey through THIS window; switching workspaces
   * pushes too (the next entry's `workspaceId` may differ). History is
   * window-local — each Tauri window has its own JS context, hence its own
   * Zustand store, hence its own stack. Not persisted across launches.
   */
  navHistory: NavEntry[];
  navIndex: number;
  /** Step back/forward through the unified history. No-op at the edges. */
  navigateBack: () => void;
  navigateForward: () => void;
  /**
   * Re-send the most recent user turn in this conversation as a new run. The
   * previous assistant reply is left as history; the regen lands as a fresh
   * turn. No-op if there is no preceding user turn or a run is already in
   * flight.
   */
  regenerateLastTurn: () => Promise<void>;
  // What acts on a path does so in the active folder, or in `workspaceId`.
  closeFileTab: (filePath: string, workspaceId?: string) => void;
  /** Drag-to-reorder: move an open tab to sit just before another. */
  reorderTab: (fromPath: string, toPath: string, workspaceId?: string) => void;
  createNote: (seed?: { relativePath?: string; content?: string; dir?: string; workspaceId?: string }) => Promise<void>;
  createFolder: (relativePath: string, workspaceId?: string) => Promise<void>;
  /** Move a folder + its contents to trash and prune all state under it. */
  deleteFolder: (folderPath: string, workspaceId?: string) => Promise<void>;
  /** Copy a note, or a folder with everything in it, beside itself as `<name> copy`. */
  duplicatePath: (relativePath: string, workspaceId?: string) => Promise<void>;
  /** Move a folder, with everything in it, into `intoFolder` ("" is the workspace's top). */
  moveFolder: (folderPath: string, intoFolder: string, workspaceId?: string) => Promise<void>;
  /** Move a note or folder to `to`, in another of the user's folders. */
  moveBetweenFolders: (from: FilePlace, to: FilePlace) => Promise<void>;
  /**
   * Directory a plain "New note" lands in — set by selecting a folder (or a
   * file → its parent) in the tree. `""` = workspace root. Both the sidebar
   * "New note" button and the folder menu's "New note here" honor it; the
   * tree highlights the current target folder so it's visible where a note goes.
   */
  newNoteDir: string;
  setNewNoteDir: (dir: string) => void;
  deleteActiveFile: () => Promise<void>;
  deleteFile: (relativePath: string, workspaceId?: string) => Promise<void>;
  handleFsEvent: (workspaceId: string, event: WorkspaceFsEvent) => Promise<void>;
  /** One reconciling scan (storm-guarded, min-interval on repeats) — the
   * consistency fallback behind watcher gaps and window-focus refreshes. */
  refreshWorkspaceTree: (workspaceId?: string) => Promise<void>;
  hydrateWorkspaces: (workspaceList: WorkspaceListResult) => void;
  onboarding: OnboardingState;
  onboardingComplete: () => boolean;
  setOnboarding: (onboarding: OnboardingState) => void;
  /** `attempt` is internal to the boot-scan backoff retry; callers pass nothing. */
  loadWorkspaceFiles: (workspaceId: string, attempt?: number) => Promise<void>;
  newChat: () => Promise<void>;
  /**
   * Per-workspace conversation history, newest activity first, *including*
   * archived ones (the UI filters by the `archived` flag). Keyed by
   * workspace id. Loaded on workspace open and refreshed after any mutation.
   */
  conversations: Record<string, ConversationSummary[]>;
  /** (Re)load the history list for a workspace from persistence. */
  loadConversations: (workspaceId: string) => Promise<void>;
  /** Open a conversation in the panel: hydrate its thread + bump its
   * last-opened. No-op while the current thread is mid-run. */
  openConversation: (conversationId: string, workspaceId?: string) => Promise<void>;
  /** Puts a folder's chat on screen, going to the folder if it is not shown. */
  showChatOf: (workspaceId: string) => void;
  /**
   * Open a conversation from the sidebar Chat tab: reveals the chat pane if
   * hidden (without touching the editor pane) and pulses the panel border
   * to draw the eye. Delegates the hydrate/bookkeeping to
   * {@link openConversation}. */
  openConversationFromSidebar: (conversationId: string, workspaceId?: string) => Promise<void>;
  /** Set (null clears to derived) a conversation's title — optimistic. */
  renameConversation: (conversationId: string, title: string | null, workspaceId?: string) => Promise<void>;
  /** Archive / un-archive — optimistic; archiving the open one opens the next. */
  archiveConversation: (conversationId: string, archived: boolean, workspaceId?: string) => Promise<void>;
  /** Soft-delete with a grace window: the row leaves the list immediately and
   * the persisted delete commits after a delay unless undone. */
  deleteConversation: (conversationId: string, workspaceId?: string) => Promise<void>;
  /** Cancel a pending delete within its grace window and restore the row. */
  undoDeleteConversation: (conversationId: string) => void;
  /** Duplicate a conversation and open the copy — optimistic. */
  duplicateConversation: (conversationId: string, workspaceId?: string) => Promise<void>;
  /** Transient toast backing the post-delete undo affordance, or null. */
  conversationDeleteNotice: {
    workspaceId: string;
    conversationId: string;
    title: string;
  } | null;
  rebuildWorkspaceIndex: (workspaceId?: string) => Promise<void>;
  renameActiveFile: (toRelativePath: string) => Promise<void>;
  /** Rename or move one file by its path. */
  renameFile: (fromRelativePath: string, toRelativePath: string, workspaceId?: string) => Promise<void>;
  /** The user saves the note on screen. One deleted under its tab comes back. */
  saveActiveFile: () => Promise<void>;
  /** The answer when another program changed the lines the user did. */
  resolveConflict: (keep: KeptText) => Promise<void>;
  /** Puts these fields in the front matter of the note on screen. */
  setActiveProperties: (frontmatter: Frontmatter | null) => Promise<void>;
  /** Writes every unsaved note, with what is still in the editor, before
   *  something reads the files or the app goes. */
  saveAllDirtyBuffers: () => Promise<void>;
  /** Shows the note, and with it goes to its folder. */
  selectFile: (path: string, workspaceId?: string) => Promise<void>;
  /** Read the active file's buffer if it isn't loaded — the invariant that keeps
   *  the editor off a stuck "Loading file…" when the active file changes without
   *  a read (closing/deleting a tab, restoring tabs). */
  ensureActiveBuffer: () => Promise<void>;
  rejectSuggestedEdit: (suggestionId: string) => void;
  sendChatPrompt: (options?: { readOnly?: boolean }) => Promise<void>;
  sendCommentToChat: (commentId: string) => Promise<void>;
  sendCommentsToChat: (commentIds: string[]) => Promise<void>;
  setChatPrompt: (prompt: string) => void;
  /** Clear a stale run-error banner after the agent recovers (Start Ollama / Retry). */
  dismissChatRunError: () => void;
  /** Attach a file as chat context (a chip in the context row). Used by the
   * large-paste handler (spills the text to a scratch file and adds its path)
   * and by the composer's "Add this file" — with `origin: "external"` for a
   * An external file (absolute path, resolved from the loose buffer). */
  /** A note of another folder names it; else it is in the chat's own. */
  addChatFileContext: (input: { label: string; path: string; origin?: "external"; workspaceId?: string }) => void;
  /** Remove a chat context item by id (the chip's ✕). */
  removeChatContextItem: (id: string) => void;
  switchWorkspace: (workspaceId: string) => void;
  /** The files too large to read whole, by {@link largeFileKey}, with their
   *  size in bytes. They have no buffer: they are shown a window at a time. */
  largeFiles: Record<string, number>;
  /** The files refused as not UTF-8, by {@link largeFileKey}, with how many
   *  times: a new refusal means the file on disk may have changed. */
  notUtf8Files: Record<string, number>;
  /** What the user typed in the text a launch painted, before the note's live
   *  copy was there. */
  typeInPaintedFile: (workspaceId: string, relativePath: string, content: string) => void;
  workspaces: Workspace[];
}

/** The store's `set`, typed against the full combined state — every slice
 * shares it, so cross-slice updates type-check. */
export type WorkspaceStoreSet = StoreApi<WorkspaceState>["setState"];
/** The store's `get`, typed against the full combined state — lets a slice
 * call actions that live in any other slice. */
export type WorkspaceStoreGet = StoreApi<WorkspaceState>["getState"];
