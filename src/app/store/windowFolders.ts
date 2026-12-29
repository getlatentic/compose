import { switchWorkspace as switchWorkspaceIpc } from "../../lib/ipc/workspaceClient";
import type { WorkspaceState } from "./types";

/**
 * The folders this window shows together. The active one is the folder of the
 * note the user is in, and the chat stays with its own as they go between notes.
 */
export type WindowFolders = Pick<WorkspaceState, "folderIds" | "activeWorkspaceId" | "chatFolderId" | "newNoteDir">;

/** The window with these folders, in `activeId`. Its chat stays while its folder does. */
export function showingFolders(state: WindowFolders, folderIds: readonly string[], activeId: string | null): WindowFolders {
  const chatFolderId = state.chatFolderId ?? state.activeWorkspaceId;
  const ownChat = chatFolderId !== null && folderIds.includes(chatFolderId) ? chatFolderId : activeId;
  return {
    folderIds: sameIds(state.folderIds, folderIds) ? state.folderIds : [...folderIds],
    activeWorkspaceId: activeId,
    chatFolderId: folderIds.length > 1 ? ownChat : null,
    newNoteDir: activeId === state.activeWorkspaceId ? state.newNoteDir : "",
  };
}

/** The window in this folder: one not shown yet takes the place of them all. */
export function inFolder(state: WindowFolders, folderId: string): WindowFolders {
  return showingFolders(state, state.folderIds.includes(folderId) ? state.folderIds : [folderId], folderId);
}

function sameIds(one: readonly string[], other: readonly string[]): boolean {
  return one.length === other.length && one.every((id, index) => id === other[index]);
}

let told: Promise<unknown> = Promise.resolve();

/** Tells the app which folder the window is in, for the next launch. In turn:
 *  of two folders told at once, the later is where the user is. */
export function tellFolder(folderId: string): void {
  told = told.then(() => switchWorkspaceIpc(folderId)).catch(() => undefined);
}

/** The same, for a step that may have stayed in the folder. */
export function tellFolderAfter(before: WindowFolders, now: WindowFolders): void {
  if (now.activeWorkspaceId && now.activeWorkspaceId !== before.activeWorkspaceId) tellFolder(now.activeWorkspaceId);
}
