import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast } from "../../features/toast/toastStore";
import {
  createFile as createFileIpc,
  createFolder as createFolderIpc,
  deleteFile as deleteFileIpc,
  deleteFolder as deleteFolderIpc,
  renameFile as renameFileIpc,
} from "../../lib/ipc/filesClient";
import { applyFileBuffer, removeDeletedFile, removeWorkspaceFolder } from "../workspace/files";
import { openWorkspaceFile } from "../workspace/tabs";
import { moveWorkspacePaths } from "../workspace/movePaths";
import type { WorkspaceFileEntry } from "../workspace/types";
import { flushActiveEditor } from "../../lib/editor/editorFlush";
import { saveLargeDocuments } from "../../lib/editor/largeDocumentSaves";
import { commitOutgoingFile } from "./editorHandoff";
import { newNoteFolder, nextUntitledPath, updateWorkspace } from "./internals";
import { persistComments, persistTabs } from "./persistence";
import { pruneNavHistory, renameNavHistory } from "./navigation";
import { saveBeforeRemoval } from "./saveBeforeRemoval";
import { saveMoved, withoutWrites, writablePathsIn } from "./saveBuffer";
import { offerUndoDelete, offerUndoDeleteFolder } from "./undoDelete";

/** Notes being created, keyed `${workspaceId}\n${path}`: a second "New note"
 *  before the first is on disk must not pick the same name. */
const creating = new Set<string>();

/** Creating, deleting and renaming notes and folders. */
export const createFileOpsSlice = (
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
): Pick<WorkspaceState, "createNote" | "createFolder" | "deleteFolder" | "newNoteDir" | "setNewNoteDir" | "deleteActiveFile" | "deleteFile" | "renameActiveFile" | "renameFile"> => ({
  newNoteDir: "",
  setNewNoteDir: (dir) => set({ newNoteDir: dir }),
  createNote: async (seed) => {
    const workspace = get().activeWorkspace();
    if (!workspace) {
      return;
    }

    // A seed (the empty view's first "New note") writes the welcome note; the
    // plain `+` falls back to a blank untitled note — in the chosen folder
    // (`newNoteDir`, set by selecting a folder/file in the tree) or the root.
    const dir = seed?.dir ?? newNoteFolder(workspace, get().newNoteDir);
    const relativePath = seed?.relativePath ?? nextUntitledPath(workspace, dir, creating);
    const content = seed?.content ?? `# Untitled\n\n`;
    const reserved = `${workspace.id}\n${relativePath}`;
    creating.add(reserved);

    try {
      const result = await createFileIpc(workspace.id, relativePath, content);
      // The new note takes the editor: the one it leaves is saved first.
      commitOutgoingFile(get, { id: workspace.id, path: relativePath });
      const newEntry: WorkspaceFileEntry = {
        lastModifiedMs: result.lastModifiedMs,
        relativePath,
        sizeBytes: content.length,
      };
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspace.id, (item) => {
          const filesWithNew = item.files.some((entry) => entry.relativePath === relativePath)
            ? item.files
            : [...item.files, newEntry].sort((a, b) =>
                a.relativePath.localeCompare(b.relativePath),
              );
          const withBuffer = applyFileBuffer(item, relativePath, {
            content,
            lastModifiedMs: result.lastModifiedMs,
          });
          return openWorkspaceFile({ ...withBuffer, files: filesWithNew }, relativePath);
        }),
      }));
      persistTabs(get().workspaces, workspace.id);
      void get().rebuildWorkspaceIndex(workspace.id);
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not create note");
    } finally {
      creating.delete(reserved);
    }
  },
  createFolder: async (relativePath) => {
    const workspace = get().activeWorkspace();
    if (!workspace) {
      return;
    }
    try {
      await createFolderIpc(workspace.id, relativePath);
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspace.id, (item) =>
          item.folders.includes(relativePath)
            ? item
            : {
                ...item,
                folders: [...item.folders, relativePath].sort((a, b) => a.localeCompare(b)),
              },
        ),
      }));
      // New notes now default into the folder just created.
      get().setNewNoteDir(relativePath);
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not create folder");
    }
  },
  deleteFolder: async (folderPath) => {
    const workspace = get().activeWorkspace();
    if (!workspace) {
      return;
    }
    const prefix = `${folderPath}/`;
    await saveBeforeRemoval(set, get, workspace.id, (path) => path.startsWith(prefix));
    try {
      const trashedName = await withoutWrites(workspace.id, writablePathsIn(get, workspace.id, folderPath), () =>
        deleteFolderIpc(workspace.id, folderPath),
      );
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspace.id, (item) =>
          removeWorkspaceFolder(item, folderPath),
        ),
        // Prune the folder's files from nav history so Back/Forward can't
        // resurrect them.
        ...pruneNavHistory(
          state,
          (entry) =>
            !(
              entry.kind === "file" &&
              entry.workspaceId === workspace.id &&
              (entry.id === folderPath || entry.id.startsWith(prefix))
            ),
        ),
      }));
      persistTabs(get().workspaces, workspace.id);
      persistComments(get().workspaces, workspace.id, showErrorToast);
      void get().rebuildWorkspaceIndex(workspace.id);
      if (trashedName) {
        offerUndoDeleteFolder(get, workspace.id, folderPath, trashedName);
      }
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not delete folder");
    }
  },
  deleteActiveFile: async () => {
    // Deleting an external file would trash a document OUTSIDE the workspace;
    // the sidebar's remove control (stop tracking) is the affordance instead.
    if (get().focusedArea === "loose") {
      showErrorToast("External files can't be deleted from Compose — remove them from the list instead.");
      return;
    }
    const filePath = get().activeWorkspace()?.activeFilePath;
    if (filePath) {
      await get().deleteFile(filePath);
    }
  },
  deleteFile: async (relativePath: string) => {
    const workspace = get().activeWorkspace();
    if (!workspace) {
      return;
    }

    await saveBeforeRemoval(set, get, workspace.id, (path) => path === relativePath);

    try {
      await withoutWrites(workspace.id, [relativePath], () => deleteFileIpc(workspace.id, relativePath));
      set((state) => ({
        // Deleting a BACKGROUND file never steals focus: the tab (if any)
        // closes in place and the active tab stays put.
        workspaces: updateWorkspace(state.workspaces, workspace.id, (item) =>
          removeDeletedFile(item, relativePath),
        ),
        // Drop the deleted file from nav history so Back/Forward can't
        // resurrect it as a dangling error tab.
        ...pruneNavHistory(
          state,
          (entry) =>
            !(
              entry.kind === "file" &&
              entry.workspaceId === workspace.id &&
              entry.id === relativePath
            ),
        ),
      }));
      persistTabs(get().workspaces, workspace.id);
      persistComments(get().workspaces, workspace.id, showErrorToast);
      void get().rebuildWorkspaceIndex(workspace.id);
      offerUndoDelete(get, workspace.id, relativePath);
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not delete file");
    }
  },
  renameActiveFile: async (toRelativePath: string) => {
    // External files are other apps' documents at their own paths — renaming
    // them belongs to Finder, not Compose (v1).
    if (get().focusedArea === "loose") {
      showErrorToast("External files can't be renamed from Compose.");
      return;
    }
    const from = get().activeWorkspace()?.activeFilePath;
    if (from) {
      await get().renameFile(from, toRelativePath);
    }
  },
  renameFile: async (from: string, toRelativePath: string) => {
    const workspace = get().activeWorkspace();
    if (!workspace) {
      return;
    }
    const trimmed = toRelativePath.trim();
    if (!trimmed || trimmed === from) {
      return;
    }

    // The editor's last edits belong to the old path's buffer, which moves.
    if (workspace.activeFilePath === from) {
      flushActiveEditor();
    }
    // A large file's edits are in the backend, against the old path: they
    // are written there before the file moves.
    await saveLargeDocuments();
    try {
      await withoutWrites(workspace.id, [from, trimmed], () => renameFileIpc(workspace.id, from, trimmed));
      // What was typed meanwhile is still the old path's, until it moves.
      if (get().activeWorkspace()?.activeFilePath === from) {
        flushActiveEditor();
      }
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspace.id, (item) =>
          moveWorkspacePaths(item, from, trimmed, Date.now()),
        ),
        ...renameNavHistory(state, workspace.id, from, trimmed),
      }));
      saveMoved(set, get, workspace.id, [trimmed]);
      persistTabs(get().workspaces, workspace.id);
      persistComments(get().workspaces, workspace.id, showErrorToast);
      void get().rebuildWorkspaceIndex(workspace.id);
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not rename file");
    }
  },
});
