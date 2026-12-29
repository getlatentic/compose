import { saveLargeDocuments } from "../../lib/editor/largeDocumentSaves";
import { moveBetweenFolders as moveBetweenFoldersIpc } from "../../lib/ipc/filesClient";
import { showErrorToast } from "../../features/toast/toastStore";
import { commentsMovedBetween, commentsSaved, persistComments } from "./commentSaves";
import { errorMessage } from "./internals";
import { followMoveBetween } from "./moves";
import { asOwnWorkAt } from "./ownWork";
import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";

/** Moving a note or folder to another of the user's folders. */
export const createMoveBetweenSlice = (set: WorkspaceStoreSet, get: WorkspaceStoreGet): Pick<WorkspaceState, "moveBetweenFolders"> => ({
  moveBetweenFolders: async (from, to) => {
    // A large file's edits, and a comment just made, are written where it was first.
    await Promise.all([saveLargeDocuments(), commentsSaved(from.workspaceId)]);
    try {
      const isMoved = await asOwnWorkAt([from, to], () => moveBetweenFoldersIpc(from, to));
      if (!isMoved) return;
    } catch (error) {
      showErrorToast(errorMessage(error, "Could not move it to the other folder"));
      return;
    }
    const move = { from, to, timestamp: Date.now() };
    commentsMovedBetween(move);
    followMoveBetween(set, get, move);
    persistComments(get, from.workspaceId);
    persistComments(get, to.workspaceId);
  },
});
