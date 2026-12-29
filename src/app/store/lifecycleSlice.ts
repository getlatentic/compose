import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { LOOSE_WORKSPACE_ID, createLooseWorkspace, createWorkspaceFromPath, hydrateWorkspaceRecords, realWorkspaces } from "../workspace/workspaces";
import { applyFileSnapshot, applyScanResult } from "../workspace/files";
import { openWorkspaceFile } from "../workspace/tabs";
import type { WorkspaceListResult } from "../workspace/types";
import { loadBufferIfMissing } from "./bufferLoader";
import { useIndexStore } from "./indexStore";
import {
  loadActiveConversation,
} from "../../lib/ipc/conversationsClient";
import { selectChatWorkspace } from "./activeWorkspace";
import { inFolder, showingFolders, tellFolder } from "./windowFolders";
import { readComments } from "./commentSaves";
import { chatFound, isChatRead } from "./conversationsHelpers";
import {
  persistTabs,
} from "./persistence";
import {
  pushNavEntry,
} from "./navigation";
import {
  scanFolders,
  scanWorkspace,
  snapshotWorkspaceFiles,
} from "../../lib/ipc/filesClient";
import {
  rebuildWorkspaceIndex as rebuildWorkspaceIndexIpc,
} from "../../lib/ipc/indexClient";
import {
  updateWorkspace,
} from "./internals";

/**
 * Run a task once the app is idle. Keeps a heavy job (the full search-index
 * build) off the launch critical path: run inline with load it competes with
 * first paint and makes a large workspace feel slow to open. Falls back to a
 * short timeout where `requestIdleCallback` is unavailable (e.g. jsdom).
 */
function whenIdle(task: () => void): void {
  if (typeof requestIdleCallback === "function") {
    requestIdleCallback(() => task(), { timeout: 2000 });
  } else {
    setTimeout(task, 1200);
  }
}

/** The folder's note that the editor shows, or none: only that one is read. */
function noteOnScreen(get: WorkspaceStoreGet, workspaceId: string): string {
  const { activeWorkspaceId, workspaces } = get();
  if (activeWorkspaceId !== workspaceId) return "";
  return workspaces.find((item) => item.id === workspaceId)?.activeFilePath ?? "";
}

export const createLifecycleSlice = (
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
): Pick<WorkspaceState, "activeWorkspace" | "chatWorkspace" | "activeWorkspaceId" | "folderIds" | "chatFolderId" | "workspaces" | "addWorkspace" | "switchWorkspace" | "hydrateWorkspaces" | "loadWorkspaceFiles" | "rebuildWorkspaceIndex"> => ({
  activeWorkspace: () => {
    const { activeWorkspaceId, workspaces } = get();
    return workspaces.find((workspace) => workspace.id === activeWorkspaceId) ?? null;
  },
  chatWorkspace: () => selectChatWorkspace(get()),
  activeWorkspaceId: null,
  folderIds: [],
  chatFolderId: null,
  // The loose pseudo-workspace (external files) is always present and
  // always LAST; `activeWorkspaceId` never points at it — `focusedArea` says
  // whether the editor is showing one of its files.
  workspaces: [createLooseWorkspace()],
  addWorkspace: (path: string) => {
    const workspace = createWorkspaceFromPath(path);

    set((state) => {
      const existingWorkspace = state.workspaces.find((item) => item.id === workspace.id);
      if (existingWorkspace) {
        return inFolder(state, existingWorkspace.id);
      }

      // Insert before the loose pseudo-workspace so it stays last.
      const loose = state.workspaces.filter((item) => item.kind === "loose");
      return {
        ...inFolder(state, workspace.id),
        workspaces: [...realWorkspaces(state.workspaces), workspace, ...loose],
      };
    });

    return workspace.id;
  },
  switchWorkspace: (workspaceId: string) => {
    const workspace = get().workspaces.find((item) => item.id === workspaceId);
    if (!workspace || workspace.kind === "loose") {
      return;
    }

    const nowMs = Date.now();
    set((state) => {
      const updated = updateWorkspace(state.workspaces, workspaceId, (item) => ({
        ...item,
        lastOpenedAt: nowMs,
      }));
      // Push a nav entry for the workspace's active file (or its first file)
      // so back/forward steps return to the right document. No active file →
      // skip the push; the next selectFile/openConversation will record one.
      const target = workspace.activeFilePath;
      const navPatch = target
        ? pushNavEntry(state, { kind: "file", id: target, workspaceId })
        : null;
      // Switching workspaces hands the editor to that workspace's document.
      return {
        ...inFolder(state, workspace.id),
        workspaces: updated,
        focusedArea: "workspace" as const,
        ...(navPatch ?? {}),
      };
    });
    // Persist the active workspace AND its open timestamp on the backend so the
    // next launch restores this workspace (workspace_switch is the only command
    // that writes active_workspace_id; mark_opened bumps last_opened_at only).
    tellFolder(workspaceId);
  },
  hydrateWorkspaces: (workspaceList: WorkspaceListResult) => {
    set((state) => {
      // Records cover only REAL workspaces — carry the loose pseudo-workspace
      // (and its open external files) across every hydrate, kept last.
      const loose =
        state.workspaces.find((workspace) => workspace.kind === "loose") ??
        createLooseWorkspace();
      const real = hydrateWorkspaceRecords(
        realWorkspaces(state.workspaces),
        workspaceList.workspaces,
      );
      return {
        ...showingFolders(state, workspaceList.shownWorkspaceIds, workspaceList.activeWorkspaceId),
        onboarding: workspaceList.onboarding,
        workspaces: [...real, loose],
      };
    });
  },
  loadWorkspaceFiles: async (workspaceId, attempt = 1) => {
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspaceId, (item) =>
        item.scanState === "loading" ? item : { ...item, scanState: "loading", scanError: null },
      ),
    }));

    // Paint the tree from the last scan's inventory the moment it lands, and
    // never hold the walk behind it: the two race, and the walk always wins the
    // final say. Losing the race is fine — `applyFileSnapshot` declines to
    // overwrite a list the real scan already produced. No snapshot at all is a
    // normal first launch, which is why the failure here is silent rather than
    // surfaced: the walk below is the answer either way.
    void snapshotWorkspaceFiles(workspaceId)
      .then((snapshot) => {
        set((state) => ({
          workspaces: updateWorkspace(state.workspaces, workspaceId, (item) =>
            applyFileSnapshot(item, snapshot),
          ),
        }));
      })
      .catch(() => {});

    // The file already open (a reopened workspace) is known before the scan —
    // open its note CONCURRENTLY with the scan/comments/conversation so the
    // editor paints in one round-trip, not a second sequential read. A fresh
    // folder has no active file yet; its note is opened after the scan.
    const folder = get().workspaces.find((item) => item.id === workspaceId);
    const chat = folder?.chatThread;
    const knownActiveFile = noteOnScreen(get, workspaceId);
    try {
      // Independent IPC calls, run concurrently rather than awaited in series —
      // the load is a single round-trip instead of four.
      const [entries, folders, conversation] = await Promise.all([
        scanWorkspace(workspaceId),
        scanFolders(workspaceId).catch(() => [] as string[]),
        // Active conversation (most-recently-OPENED, non-archived) so the chat
        // survives reload. Best-effort — a failure mustn't block the scan.
        // A chat this window has going already stays.
        isChatRead(chat)
          ? loadActiveConversation(workspaceId, { had: chat?.conversationId ?? undefined }).catch(() => undefined)
          : undefined,
        loadBufferIfMissing(set, get, workspaceId, knownActiveFile),
        // Guarded so only the SCAN owns the catch below — a comments hiccup must
        // not read as "couldn't read your vault" or enter the scan retry.
        readComments(set, get, workspaceId).catch(() => undefined),
      ]);
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspaceId, (item) => {
          const scanned = applyScanResult(
            { ...item, folders },
            entries,
          );
          // Open the seeded Welcome note (or the first note) as PART of the scan
          // result — a freshly opened folder (the onboarding starter, or any
          // first open) then resolves straight to a document, with no "No note
          // open" flicker between the scan landing and the file opening.
          // One shown beside the folder the user is in opens nothing.
          const withActiveFile =
            state.activeWorkspaceId === workspaceId &&
            !scanned.activeFilePath &&
            scanned.openFilePaths.length === 0 &&
            scanned.files.length > 0
              ? openWorkspaceFile(
                  scanned,
                  (
                    scanned.files.find((entry) => entry.relativePath === "Welcome.md") ??
                    scanned.files[0]
                  ).relativePath,
                )
              : scanned;
          // What was said since it was read is newer than what was read.
          return conversation === undefined || withActiveFile.chatThread.messages !== chat?.messages
            ? withActiveFile
            : { ...withActiveFile, chatThread: chatFound(withActiveFile.chatThread, conversation) };
        }),
      }));
      persistTabs(get().workspaces, workspaceId);
      // Populate the conversation history list for the panel's switcher.
      void get().loadConversations(workspaceId);

      await loadBufferIfMissing(set, get, workspaceId, noteOnScreen(get, workspaceId));
      // Build the search index off the launch path: for a large workspace the
      // full snapshot build is CPU-heavy and, run inline with load, competes
      // with first paint. Defer to idle — search shows "Indexing…" until it lands.
      whenIdle(() => void get().rebuildWorkspaceIndex(workspaceId));
    } catch (error) {
      // A scan/load failure at boot is usually transient — the iCloud vault not
      // yet materialized, or a relaunch racing the previous instance's handles.
      // Re-read after a backoff so it heals itself once the vault is readable,
      // rather than stranding the tree on a false "no notes". Retry only while
      // this workspace is still shown, and only a few times before
      // giving up to a retryable "failed" state (the tree shows a Retry button).
      const MAX_ATTEMPTS = 4;
      if (attempt < MAX_ATTEMPTS && get().folderIds.includes(workspaceId)) {
        const delayMs = [1000, 2500, 5000][attempt - 1] ?? 5000;
        setTimeout(() => void get().loadWorkspaceFiles(workspaceId, attempt + 1), delayMs);
      } else {
        const message = error instanceof Error ? error.message : "Workspace scan failed";
        set((state) => ({
          workspaces: updateWorkspace(state.workspaces, workspaceId, (item) => ({
            ...item,
            scanError: message,
            scanState: "failed",
          })),
        }));
      }
    }
  },
  rebuildWorkspaceIndex: async (workspaceId?: string) => {
    const targetWorkspaceId = workspaceId ?? get().activeWorkspaceId;
    // External files are plain documents — no search index (v1).
    if (!targetWorkspaceId || targetWorkspaceId === LOOSE_WORKSPACE_ID) {
      return;
    }
    const inFlight = indexRebuildFlights.get(targetWorkspaceId);
    if (inFlight) {
      // A crawl is running: remember that the workspace changed again and let
      // ONE trailing run pick everything up — a burst of saves must not queue
      // a burst of full crawls.
      inFlight.trailing = true;
      return inFlight.current;
    }

    const flight = { current: Promise.resolve(), trailing: false };
    flight.current = (async () => {
      // The index lives in its own store (useIndexStore) — NOT on the workspace —
      // so a rebuild on every save doesn't churn the workspace object and
      // re-render the file tree / tabs / sidebar.
      do {
        flight.trailing = false;
        useIndexStore.getState().setIndexing(targetWorkspaceId);
        try {
          const snapshot = await rebuildWorkspaceIndexIpc(targetWorkspaceId);
          useIndexStore.getState().setSnapshot(targetWorkspaceId, snapshot);
        } catch (error) {
          useIndexStore.getState().setFailed(targetWorkspaceId, error instanceof Error ? error.message : "Workspace index failed");
        }
      } while (flight.trailing);
      indexRebuildFlights.delete(targetWorkspaceId);
    })();
    indexRebuildFlights.set(targetWorkspaceId, flight);
    return flight.current;
  },
});

/** One in-flight index crawl per workspace plus at most one coalesced
 * trailing run — rebuilds are requested on every save/rename/delete, watcher
 * event, and search open, and each is a full-vault crawl. */
const indexRebuildFlights = new Map<string, { current: Promise<void>; trailing: boolean }>();
