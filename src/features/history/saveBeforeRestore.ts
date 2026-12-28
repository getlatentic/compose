import { selectFocusedWorkspace } from "../../app/store/activeWorkspace";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { flushActiveEditor } from "../../lib/editor/editorFlush";

const hasUnsavedEdits = () => {
  const note = selectFocusedWorkspace(useWorkspaceStore.getState());
  return Boolean(note?.fileContents[note.activeFilePath]?.dirty);
};

/** Saves the note on screen, so the text a restore replaces is in its history
 *  too. Throws when it could not be saved: the restore must not go on. */
export async function saveBeforeRestore(): Promise<void> {
  flushActiveEditor();
  if (!hasUnsavedEdits()) return;
  await useWorkspaceStore.getState().saveActiveFile();
  if (hasUnsavedEdits()) throw new Error("Your latest changes could not be saved, so nothing was restored.");
}
