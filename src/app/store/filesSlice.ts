import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { closeWorkspaceFileTab, openWorkspaceFile, reorderOpenTabs } from "../workspace/tabs";
import { loadBufferIfMissing } from "./bufferLoader";
import { folderFor, updateWorkspace } from "./internals";
import { persistTabs } from "./persistence";
import { pushNavEntry } from "./navigation";
import { inFolder, tellFolder, tellFolderAfter } from "./windowFolders";

/** The last tab of the active folder closed: the editor goes to a note open in
 *  another folder of the window. */
function leaveFolderWithoutTabs(set: WorkspaceStoreSet, get: WorkspaceStoreGet): void {
  const before = get();
  if (before.activeWorkspace()?.activeFilePath !== "") return;
  const withNote = before.folderIds.find((id) => before.workspaces.find((item) => item.id === id)?.activeFilePath);
  if (!withNote) return;
  set(inFolder(before, withNote));
  tellFolder(withNote);
}

export const createFilesSlice = (
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
): Pick<WorkspaceState, "activeFileBuffer" | "activeFileEntry" | "selectFile" | "ensureActiveBuffer" | "closeFileTab" | "reorderTab" | "largeFiles" | "notUtf8Files"> => ({
  activeFileBuffer: () => {
    const workspace = get().focusedWorkspace();
    if (!workspace || !workspace.activeFilePath) {
      return null;
    }
    return workspace.fileContents[workspace.activeFilePath] ?? null;
  },
  activeFileEntry: () => {
    const workspace = get().focusedWorkspace();
    if (!workspace || !workspace.activeFilePath) {
      return null;
    }
    return (
      workspace.files.find((entry) => entry.relativePath === workspace.activeFilePath) ?? null
    );
  },
  selectFile: async (path, workspaceId) => {
    const workspace = folderFor(get, workspaceId);
    if (!workspace) {
      return;
    }
    const before = get();

    set((state) => {
      const updated = updateWorkspace(state.workspaces, workspace.id, (item) =>
        openWorkspaceFile(item, path),
      );
      const navPatch = pushNavEntry(state, {
        kind: "file",
        id: path,
        workspaceId: workspace.id,
      });
      return {
        ...inFolder(state, workspace.id),
        workspaces: updated,
        focusedArea: "workspace" as const,
        ...(navPatch ?? {}),
      };
    });
    persistTabs(get().workspaces, workspace.id);
    tellFolderAfter(before, get());

    await loadBufferIfMissing(set, get, workspace.id, path);
  },
  ensureActiveBuffer: async () => {
    const workspace = get().focusedWorkspace();
    if (workspace?.activeFilePath) {
      await loadBufferIfMissing(set, get, workspace.id, workspace.activeFilePath);
    }
  },
  closeFileTab: (filePath, workspaceId) => {
    const workspace = folderFor(get, workspaceId);
    if (!workspace) {
      return;
    }

    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspace.id, (item) =>
        closeWorkspaceFileTab(item, filePath),
      ),
    }));
    persistTabs(get().workspaces, workspace.id);
    leaveFolderWithoutTabs(set, get);
  },
  reorderTab: (fromPath, toPath, workspaceId) => {
    const workspace = folderFor(get, workspaceId);
    if (!workspace) {
      return;
    }
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspace.id, (item) => ({
        ...item,
        openFilePaths: reorderOpenTabs(item.openFilePaths, fromPath, toPath),
      })),
    }));
    persistTabs(get().workspaces, workspace.id);
  },
  largeFiles: {},
  notUtf8Files: {},
});
