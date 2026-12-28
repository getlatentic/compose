import { flushActiveEditor } from "../lib/editor/editorFlush";
import { saveLargeDocuments } from "../lib/editor/largeDocumentSaves";
import { within } from "../lib/within";
import { keepBeside } from "./store/unsavedCopies";
import { useWorkspaceStore } from "./workspaceStore";

/** Quitting waits five seconds in all, as `quit.rs` does. The saves leave time
 *  for the copies of what a stuck disk did not take. */
const LONGEST_SAVES_MS = 3000;
const LONGEST_COPIES_MS = 2000;

/** Writes every unsaved note and every large file on screen, with what was
 *  typed a moment ago, before the app goes. */
export async function saveEverything(): Promise<void> {
  // Twice: more may be typed while a slow disk takes the first.
  await within(LONGEST_SAVES_MS, saveAll().then(saveAll));
  flushActiveEditor();
  await within(LONGEST_COPIES_MS, keepUnsavedEdits());
}

async function saveAll(): Promise<void> {
  await Promise.all([useWorkspaceStore.getState().saveAllDirtyBuffers(), saveLargeDocuments()]);
}

/** What is still unsaved has no file to go in: the user has not said which text
 *  to keep, the note was deleted by another program, or its save failed. With no
 *  time left to ask, each goes in a new file beside its note. */
async function keepUnsavedEdits(): Promise<void> {
  const keeps = useWorkspaceStore.getState().workspaces.flatMap((workspace) =>
    Object.entries(workspace.fileContents)
      .filter(([, buffer]) => buffer.dirty)
      .map(([path, buffer]) => keepBeside(workspace, path, buffer)),
  );
  await Promise.allSettled(keeps);
}
