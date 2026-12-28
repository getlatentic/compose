import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast } from "../../features/toast/toastStore";
import { FileConflictError } from "../../lib/ipc/filesClient";
import { applyWorkspaceDocumentChanges } from "../workspace/comments";
import { applyFileBuffer } from "../workspace/files";
import type { DocumentTextChange } from "../workspace/types";
import { flushActiveEditor } from "../../lib/editor/editorFlush";
import { readFileFor } from "./bufferIo";
import { updateWorkspace } from "./internals";
import { persistComments } from "./persistence";
import { saveBuffer } from "./saveBuffer";

/** Reading, saving and editing the content of open files. */
export const createFileSaveSlice = (
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
): Pick<WorkspaceState, "reloadActiveFile" | "saveActiveFile" | "saveAllDirtyBuffers" | "updateActiveContent" | "updateFileContent"> => ({
  reloadActiveFile: async () => {
    const workspace = get().focusedWorkspace();
    if (!workspace || !workspace.activeFilePath) {
      return;
    }
    const filePath = workspace.activeFilePath;
    try {
      const buffer = await readFileFor(workspace, filePath);
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspace.id, (item) =>
          applyFileBuffer(item, filePath, buffer),
        ),
      }));
      void get().rebuildWorkspaceIndex(workspace.id);
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not reload file");
    }
  },
  saveActiveFile: async (options?: { implicit?: boolean }) => {
    // Pull the editor's live content into the buffer FIRST. The editor's
    // buffer update is debounced 500ms, so without this a Cmd+S (or
    // autosave) within that window would persist stale text — confirmed
    // data-loss bug. `flushActiveEditor` runs the editor's flush
    // synchronously (Zustand set), so the buffer read below is current.
    flushActiveEditor();
    const workspace = get().focusedWorkspace();
    if (!workspace || !workspace.activeFilePath) {
      return;
    }
    const filePath = workspace.activeFilePath;
    const buffer = workspace.fileContents[filePath];
    if (!buffer) {
      return;
    }
    // An IMPLICIT save (autosave, quit flush) must never re-create a file that
    // was deleted under the tab — that resurrection made deletes look like
    // no-ops. An explicit Cmd+S on a kept dirty tab still writes: that
    // is the user deliberately bringing the note back. For external files the
    // list entry plays the same role: removing one stops its implicit saves.
    if (
      options?.implicit &&
      !workspace.files.some((entry) => entry.relativePath === filePath)
    ) {
      return;
    }

    // While the user is asked which text to keep, only their answer writes.
    if (options?.implicit && buffer.conflict) {
      return;
    }

    try {
      await saveBuffer(set, get, workspace.id, filePath, { replaceOther: buffer.conflict });
      void get().rebuildWorkspaceIndex(workspace.id);
    } catch (error) {
      if (error instanceof FileConflictError) {
        showErrorToast("This note changed on disk. Choose which text to keep.");
        return;
      }
      showErrorToast(error instanceof Error ? error.message : "Save failed");
    }
  },
  saveAllDirtyBuffers: async () => {
    // Flush the active editor (its buffer write is 500ms debounced), then write
    // EVERY dirty buffer across all workspaces — including background tabs that
    // never autosave on their own, and external files in the loose workspace.
    // This is the flush-on-quit so closing the app doesn't drop unsaved edits
    //. Best-effort per file: one failure (e.g. a disk conflict) must not
    // block the others or trap the user's quit.
    flushActiveEditor();
    const writes: Promise<unknown>[] = [];
    for (const workspace of get().workspaces) {
      for (const [filePath, buffer] of Object.entries(workspace.fileContents)) {
        if (!buffer.dirty || buffer.conflict) {
          continue;
        }
        // Quit-flush is an implicit save: a buffer whose file was deleted
        // (externally or by us) must not resurrect it on exit.
        if (!workspace.files.some((entry) => entry.relativePath === filePath)) {
          continue;
        }
        writes.push(saveBuffer(set, get, workspace.id, filePath).catch(() => undefined));
      }
    }
    await Promise.all(writes);
  },
  updateActiveContent: (markdown: string, changes: DocumentTextChange[] = []) => {
    const workspace = get().focusedWorkspace();
    if (!workspace || !workspace.activeFilePath) {
      return;
    }
    get().updateFileContent(workspace.id, workspace.activeFilePath, markdown, changes);
  },
  updateFileContent: (workspaceId, relativePath, markdown, changes = []) => {
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspaceId, (item) =>
        applyWorkspaceDocumentChanges(item, relativePath, markdown, changes, Date.now()),
      ),
    }));
    if (changes.length > 0) {
      persistComments(get().workspaces, workspaceId, showErrorToast);
    }
  },
});
