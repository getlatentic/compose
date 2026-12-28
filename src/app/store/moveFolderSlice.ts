import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast } from "../../features/toast/toastStore";
import { flushActiveEditor } from "../../lib/editor/editorFlush";
import { saveLargeDocuments } from "../../lib/editor/largeDocumentSaves";
import { moveFolder as moveFolderIpc } from "../../lib/ipc/filesClient";
import { movedPath, moveWorkspacePaths } from "../workspace/movePaths";
import { updateWorkspace } from "./internals";
import { persistComments, persistTabs } from "./persistence";
import { openNotesIn, saveMoved, withoutWrites, writablePathsIn } from "./saveBuffer";

function folderName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

/** Move a folder from the tree into another folder. */
export const createMoveFolderSlice = (
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
): Pick<WorkspaceState, "moveFolder"> => ({
  moveFolder: async (folderPath, intoFolder) => {
    const workspace = get().activeWorkspace();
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
    // Unsaved text is written under the old paths before they go away.
    flushActiveEditor();
    await saveLargeDocuments();
    await get().saveAllDirtyBuffers();
    try {
      const paths = [...writablePathsIn(get, workspace.id, folderPath), target];
      const moved = await withoutWrites(workspace.id, paths, () =>
        moveFolderIpc(workspace.id, folderPath, target),
      );
      if (!moved) {
        return;
      }
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not move the folder");
      return;
    }
    // What was typed meanwhile is still the old path's, until it moves.
    flushActiveEditor();
    const move = (path: string) => movedPath(path, folderPath, target);
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspace.id, (item) =>
        moveWorkspacePaths(item, folderPath, target, Date.now()),
      ),
      newNoteDir: move(state.newNoteDir),
      navHistory: state.navHistory.map((entry) =>
        entry.kind === "file" && entry.workspaceId === workspace.id ? { ...entry, id: move(entry.id) } : entry,
      ),
    }));
    saveMoved(set, get, workspace.id, openNotesIn(get, workspace.id, target));
    persistTabs(get().workspaces, workspace.id);
    persistComments(get().workspaces, workspace.id, showErrorToast);
    void get().rebuildWorkspaceIndex(workspace.id);
  },
});
