import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast } from "../../features/toast/toastStore";
import { saveLargeDocuments } from "../../lib/editor/largeDocumentSaves";
import { duplicatePath as duplicatePathIpc } from "../../lib/ipc/filesClient";
import { addTreeEntries } from "../workspace/files";
import { folderFor, updateWorkspace } from "./internals";

/** Duplicate a note or a folder from the tree. */
export const createDuplicateSlice = (
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
): Pick<WorkspaceState, "duplicatePath"> => ({
  duplicatePath: async (relativePath, workspaceId) => {
    const workspace = folderFor(get, workspaceId);
    if (!workspace) {
      return;
    }
    // The copy is made from the disk, so unsaved edits are written first.
    await saveLargeDocuments();
    await get().saveAllDirtyBuffers();
    try {
      const copy = await duplicatePathIpc(workspace.id, relativePath);
      if (!copy) {
        return;
      }
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspace.id, (item) => addTreeEntries(item, copy)),
      }));
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not duplicate");
    }
  },
});
