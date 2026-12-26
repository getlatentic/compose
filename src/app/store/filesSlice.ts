import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { closeWorkspaceFileTab, openWorkspaceFile, reorderOpenTabs } from "../workspace/tabs";
import { loadBufferIfMissing } from "./bufferLoader";
import { commitOutgoingFile } from "./editorHandoff";
import { updateWorkspace } from "./internals";
import { persistTabs } from "./persistence";
import { pushNavEntry } from "./navigation";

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
  selectFile: async (path: string) => {
    const workspace = get().activeWorkspace();
    if (!workspace) {
      return;
    }

    // Persist the OUTGOING file — whatever the editor shows, possibly an
    // external one — before switching, so a quick tab switch (before the ~1s
    // autosave fires) never strands its edits off-disk.
    commitOutgoingFile(get, { id: workspace.id, path });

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
        workspaces: updated,
        focusedArea: "workspace" as const,
        ...(navPatch ?? {}),
      };
    });
    persistTabs(get().workspaces, workspace.id);

    await loadBufferIfMissing(set, get, workspace.id, path);
  },
  ensureActiveBuffer: async () => {
    const workspace = get().focusedWorkspace();
    if (workspace?.activeFilePath) {
      await loadBufferIfMissing(set, get, workspace.id, workspace.activeFilePath);
    }
  },
  closeFileTab: (filePath: string) => {
    const workspace = get().activeWorkspace();
    if (!workspace) {
      return;
    }

    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspace.id, (item) =>
        closeWorkspaceFileTab(item, filePath),
      ),
    }));
    persistTabs(get().workspaces, workspace.id);
  },
  reorderTab: (fromPath, toPath) => {
    const workspace = get().activeWorkspace();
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
  notUtf8Files: [],
});
