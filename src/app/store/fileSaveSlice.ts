import { serializeMarkdown, parseFrontmatter } from "@latentic/live-markdown";

import { showErrorToast } from "../../features/toast/toastStore";
import type { OpenNote } from "../../lib/documents/openNote";
import { flushActiveEditor } from "../../lib/editor/editorFlush";
import { saveLiveNotes, type NoteState } from "../../lib/ipc/liveNotesClient";
import { typeInPainted } from "../workspace/files";
import { loadBufferIfMissing } from "./bufferLoader";
import { errorMessage, updateWorkspace } from "./internals";
import { settleNotes } from "./openNotes";
import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";

/** The note of the file the editor shows, opened if a launch only painted it. */
async function shownNote(set: WorkspaceStoreSet, get: WorkspaceStoreGet): Promise<OpenNote | null> {
  flushActiveEditor();
  const shown = get().focusedWorkspace();
  if (!shown?.activeFilePath) return null;
  const { id, activeFilePath } = shown;
  await loadBufferIfMissing(set, get, id, activeFilePath);
  return get().workspaces.find((item) => item.id === id)?.fileContents[activeFilePath]?.note ?? null;
}

/** Saving, and the user's word on what a note holds. Typing goes from the
 *  editor to the note's live copy, and the app saves it by itself. */
export const createFileSaveSlice = (
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
): Pick<WorkspaceState, "saveActiveFile" | "saveAllDirtyBuffers" | "resolveConflict" | "setActiveProperties" | "typeInPaintedFile"> => ({
  saveActiveFile: async () => {
    let state: NoteState | undefined;
    try {
      // The user asked: a note deleted under its tab comes back.
      state = await (await shownNote(set, get))?.save({ bringBack: true });
    } catch (error) {
      showErrorToast(errorMessage(error, "Save failed"));
      return;
    }
    if (state?.isAsking) {
      showErrorToast("This note changed on disk. Choose which text to keep.");
    } else if (state?.error) {
      showErrorToast(`Save failed: ${state.error}`);
    }
  },
  saveAllDirtyBuffers: async () => {
    const painted = get().workspaces.flatMap(({ id, fileContents }) =>
      Object.entries(fileContents).flatMap(([path, { dirty, note }]) => (dirty && !note ? [{ id, path }] : [])),
    );
    await Promise.all(painted.map(({ id, path }) => loadBufferIfMissing(set, get, id, path)));
    await settleNotes(get);
    await saveLiveNotes();
  },
  resolveConflict: async (keep) => {
    try {
      await (await shownNote(set, get))?.resolve(keep);
    } catch (error) {
      showErrorToast(errorMessage(error, "Could not take that text"));
    }
  },
  setActiveProperties: async (frontmatter) => {
    try {
      const note = await shownNote(set, get);
      // The rest of the head, such as the blank lines after it, stays.
      await note?.setHead(serializeMarkdown({ ...parseFrontmatter(note.document.head), frontmatter, body: "" }));
    } catch (error) {
      showErrorToast(errorMessage(error, "Could not change the properties"));
    }
  },
  typeInPaintedFile: (workspaceId, relativePath, content) =>
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspaceId, (item) => typeInPainted(item, relativePath, content)),
    })),
});
