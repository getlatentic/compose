import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { moveInChats } from "../workspace/chatFiles";
import { moveBetween, type MoveBetween } from "../workspace/moveBetween";
import { isAt, movedPath, moveWorkspacePaths } from "../workspace/movePaths";
import { updateWorkspace } from "./internals";
import { persistTabs } from "./persistence";
import { inFolder, tellFolderAfter } from "./windowFolders";

/** The note or folder at `from` is at `to` now: tabs, tree, comments, chats and history
 *  follow it. */
export function followMove(set: WorkspaceStoreSet, get: WorkspaceStoreGet, workspaceId: string, from: string, to: string, timestamp: number): void {
  const move = (path: string) => movedPath(path, from, to);
  set((state) => ({
    workspaces: moveInChats(
      updateWorkspace(state.workspaces, workspaceId, (item) => moveWorkspacePaths(item, from, to, timestamp)),
      (file) => (file.workspaceId === workspaceId ? { workspaceId, path: move(file.path) } : file),
    ),
    newNoteDir: state.activeWorkspaceId === workspaceId ? move(state.newNoteDir) : state.newNoteDir,
    navHistory: state.navHistory.map((entry) =>
      entry.kind === "file" && entry.workspaceId === workspaceId ? { ...entry, id: move(entry.id) } : entry,
    ),
  }));
  persistTabs(get().workspaces, workspaceId);
  void get().rebuildWorkspaceIndex(workspaceId);
}

/** The same, to another of the user's folders. A tab goes along where the window
 *  shows that folder, and the user with it if they were in that note. */
export function followMoveBetween(set: WorkspaceStoreSet, get: WorkspaceStoreGet, move: MoveBetween): void {
  const { from, to } = move;
  const movedPlace = <Place extends { workspaceId: string; path: string }>(file: Place) =>
    file.workspaceId === from.workspaceId && isAt(file.path, from.path)
      ? { workspaceId: to.workspaceId, path: movedPath(file.path, from.path, to.path) }
      : file;
  const before = get();
  const shows = before.folderIds.includes(to.workspaceId);
  set((state) => {
    const note = state.workspaces.find((item) => item.id === from.workspaceId)?.activeFilePath ?? "";
    const isInIt = state.activeWorkspaceId === from.workspaceId && isAt(note, from.path);
    const isNewNoteDirGone = state.activeWorkspaceId === from.workspaceId && isAt(state.newNoteDir, from.path);
    const follows = shows && isInIt;
    return {
      newNoteDir: isNewNoteDirGone ? "" : state.newNoteDir,
      ...(follows ? inFolder(state, to.workspaceId) : {}),
      workspaces: moveInChats(moveBetween(state.workspaces, move, { shows, follows }), movedPlace),
      navHistory: state.navHistory.map((entry) => {
        if (entry.kind !== "file") return entry;
        const place = movedPlace({ workspaceId: entry.workspaceId, path: entry.id });
        return { ...entry, id: place.path, workspaceId: place.workspaceId };
      }),
    };
  });
  tellFolderAfter(before, get());
  for (const id of [from.workspaceId, to.workspaceId]) {
    if (get().folderIds.includes(id)) persistTabs(get().workspaces, id);
    void get().rebuildWorkspaceIndex(id);
  }
}
