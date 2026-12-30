import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast } from "../../features/toast/toastStore";
import { saveLargeDocuments } from "../../lib/editor/largeDocumentSaves";
import { moveFolder as moveFolderIpc } from "../../lib/ipc/filesClient";
import { persistComments } from "./commentSaves";
import { folderFor } from "./internals";
import { followMove } from "./moves";
import { asOwnWork } from "./ownWork";

function folderName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

/** Move a folder from the tree into another folder. */
export const createMoveFolderSlice = (
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
): Pick<WorkspaceState, "moveFolder"> => ({
  moveFolder: async (folderPath, intoFolder, workspaceId) => {
    const workspace = folderFor(get, workspaceId);
    if (!workspace) {
      return;
    }
    if (intoFolder === folderPath || intoFolder.startsWith(`${folderPath}/`)) {
      showErrorToast("A folder can't be moved into itself.");
      return;
    }
    const target = intoFolder ? `${intoFolder}/${folderName(folderPath)}` : folderName(folderPath);
    if (target === folderPath) {
      return;
    }
    // Open notes go with their folder. A large file's edits are written there first.
    await saveLargeDocuments();
    try {
      const moved = await asOwnWork(workspace.id, [folderPath, target], () =>
        moveFolderIpc(workspace.id, folderPath, target),
      );
      if (!moved) {
        return;
      }
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not move the folder");
      return;
    }
    followMove(set, get, workspace.id, folderPath, target, Date.now());
    persistComments(get, workspace.id);
  },
});
