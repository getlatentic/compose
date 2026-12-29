import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { moveInChats } from "../workspace/chatFiles";
import { movedPath, moveWorkspacePaths } from "../workspace/movePaths";
import { updateWorkspace } from "./internals";
import { persistTabs } from "./persistence";

/** The note or folder at `from` is at `to` now: tabs, tree, comments, chats and history
 *  follow it. */
export function followMove(set: WorkspaceStoreSet, get: WorkspaceStoreGet, workspaceId: string, from: string, to: string, timestamp: number): void {
  const move = (path: string) => movedPath(path, from, to);
  set((state) => ({
    workspaces: moveInChats(
      updateWorkspace(state.workspaces, workspaceId, (item) => moveWorkspacePaths(item, from, to, timestamp)),
      workspaceId,
      move,
    ),
    newNoteDir: state.activeWorkspaceId === workspaceId ? move(state.newNoteDir) : state.newNoteDir,
    navHistory: state.navHistory.map((entry) =>
      entry.kind === "file" && entry.workspaceId === workspaceId ? { ...entry, id: move(entry.id) } : entry,
    ),
  }));
  persistTabs(get().workspaces, workspaceId);
  void get().rebuildWorkspaceIndex(workspaceId);
}
