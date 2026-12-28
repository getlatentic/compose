import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast } from "../../features/toast/toastStore";
import { flushActiveEditor } from "../../lib/editor/editorFlush";
import { applyFileBuffer, applyScanResult, markBufferConflict } from "../workspace/files";
import { applyFsEvent } from "../workspace/fsEvents";
import type { WorkspaceFsEvent } from "../workspace/types";
import {
  persistComments,
  persistTabs,
} from "./persistence";
import {
  readFile as readFileIpc,
  scanFolders,
  scanWorkspace,
} from "../../lib/ipc/filesClient";
import { loadBufferIfMissing } from "./bufferLoader";
import { workEndedAt } from "./saveBuffer";
import {
  largeFileKey,
  updateWorkspace,
} from "./internals";

// Rescan storm guard: one full scan in flight per workspace, and at most ONE
// queued follow-up — a burst of rescan-worthy events (iCloud sync catching up,
// a folder dragged in) collapses to "the scan running now + one trailing scan
// that sees the final state", never N walks. Module state, keyed by workspace.
const rescanInFlight = new Set<string>();
const rescanQueued = new Set<string>();
// Focus refreshes are a cheap belt-and-braces reconcile (VS Code does the
// same) — but cmd-tabbing around shouldn't walk the vault every time.
const FOCUS_REFRESH_MIN_INTERVAL_MS = 5_000;
const lastRefreshAt = new Map<string, number>();

async function runGuardedRescan(
  workspaceId: string,
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
): Promise<void> {
  if (rescanInFlight.has(workspaceId)) {
    rescanQueued.add(workspaceId);
    return;
  }
  rescanInFlight.add(workspaceId);
  try {
    do {
      rescanQueued.delete(workspaceId);
      try {
        const [entries, folders] = await Promise.all([
          scanWorkspace(workspaceId),
          scanFolders(workspaceId).catch(() => [] as string[]),
        ]);
        lastRefreshAt.set(workspaceId, Date.now());
        set((state) => ({
          workspaces: updateWorkspace(state.workspaces, workspaceId, (item) =>
            applyScanResult({ ...item, folders }, entries),
          ),
        }));
        persistTabs(get().workspaces, workspaceId);
        persistComments(get().workspaces, workspaceId, showErrorToast);
        void get().rebuildWorkspaceIndex(workspaceId);
      } catch {
        set((state) => ({
          workspaces: updateWorkspace(state.workspaces, workspaceId, (item) => ({
            ...item,
            scanError: "Workspace rescan failed after filesystem event",
            scanState: "failed",
          })),
        }));
      }
    } while (rescanQueued.has(workspaceId));
  } finally {
    rescanInFlight.delete(workspaceId);
  }
}

/** Whether the editor is showing the note, so may hold edits its buffer lacks. */
function isOnScreen(get: WorkspaceStoreGet, workspaceId: string, relativePath: string): boolean {
  const shown = get().focusedWorkspace();
  return shown?.id === workspaceId && shown.activeFilePath === relativePath;
}

export const createFsEventsSlice = (
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
): Pick<WorkspaceState, "handleFsEvent" | "refreshWorkspaceTree"> => ({
  handleFsEvent: async (workspaceId: string, event: WorkspaceFsEvent) => {
    // The watcher may report our own write or move before it ends. The store
    // cannot tell it from another program's until then.
    if (event.kind === "modified" || event.kind === "removed" || event.kind === "created") {
      await workEndedAt(workspaceId, event.relativePath);
    }

    // The buffer decides whether a removed file's tab stays, and whether a
    // changed file is loaded again. The editor's last edits must be in it
    // first, or a file with unsaved typing looks clean.
    if (event.kind === "removed" || (event.kind === "modified" && isOnScreen(get, workspaceId, event.relativePath))) {
      flushActiveEditor();
    }

    const workspace = get().workspaces.find((item) => item.id === workspaceId);
    if (!workspace) {
      return;
    }

    if (event.kind === "watch-error") {
      // Watching gave up (bounded restarts exhausted). Don't go silently
      // stale — tell the user how to recover.
      showErrorToast(
        "Stopped watching this folder for external changes — reopen it to resume.",
      );
      return;
    }

    const { workspace: updated, effect } = applyFsEvent(workspace, event);
    // Skip the store write when nothing changed (e.g. an echo of our own
    // autosave or create/delete — applyFsEvent returns the workspace
    // unchanged). Writing it anyway would create a fresh `workspaces` array
    // reference and re-render AppShell + the file tree for nothing.
    if (updated !== workspace) {
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspaceId, () => updated),
      }));
    }

    if (event.kind === "modified" && get().notUtf8Files[largeFileKey(workspaceId, event.relativePath)] !== undefined) {
      // It has no buffer to reload: read it again, as it may be UTF-8 now.
      await loadBufferIfMissing(set, get, workspaceId, event.relativePath);
    } else if (effect.type === "reloadFile") {
      try {
        const fileBuffer = await readFileIpc(workspaceId, effect.relativePath);
        if (isOnScreen(get, workspaceId, effect.relativePath)) {
          flushActiveEditor();
        }
        const open = get()
          .workspaces.find((item) => item.id === workspaceId)
          ?.fileContents[effect.relativePath];
        // The same text comes back after our own save when its event arrives
        // first: only the file's time is new, and the editor sees no change.
        if (open?.dirty && open.content !== fileBuffer.content) {
          // Typed while the file was being read.
          set((state) => ({
            workspaces: updateWorkspace(state.workspaces, workspaceId, (item) =>
              markBufferConflict(item, effect.relativePath),
            ),
          }));
          return;
        }
        set((state) => ({
          workspaces: updateWorkspace(state.workspaces, workspaceId, (item) =>
            applyFileBuffer(item, effect.relativePath, fileBuffer),
          ),
        }));
        void get().rebuildWorkspaceIndex(workspaceId);
      } catch {
        set((state) => ({
          workspaces: updateWorkspace(state.workspaces, workspaceId, (item) =>
            markBufferConflict(item, effect.relativePath),
          ),
        }));
      }
    } else if (effect.type === "treeChanged") {
      // The tree was patched in place (one entry added/removed) — persist the
      // (possibly closed) tabs and refresh the search index; no scan needed.
      persistTabs(get().workspaces, workspaceId);
      void get().rebuildWorkspaceIndex(workspaceId);
    } else if (effect.type === "rescan") {
      await runGuardedRescan(workspaceId, set, get);
    }
  },
  refreshWorkspaceTree: async (workspaceId?: string) => {
    const targetId = workspaceId ?? get().activeWorkspaceId;
    if (!targetId) {
      return;
    }
    const last = lastRefreshAt.get(targetId) ?? 0;
    if (Date.now() - last < FOCUS_REFRESH_MIN_INTERVAL_MS) {
      return;
    }
    await runGuardedRescan(targetId, set, get);
  },
});
