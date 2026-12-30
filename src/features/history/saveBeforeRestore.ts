import { selectFocusedWorkspace } from "../../app/store/activeWorkspace";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { flushActiveEditor } from "../../lib/editor/editorFlush";

/** Saves the note on screen, so the text a restore replaces is in its history
 *  too. Throws when it could not be saved: the restore must not go on. */
export async function saveBeforeRestore(): Promise<void> {
  flushActiveEditor();
  const shown = selectFocusedWorkspace(useWorkspaceStore.getState());
  const note = shown?.fileContents[shown.activeFilePath]?.note;
  let state = await note?.save();
  // Neither text stays: both are to be in the history.
  if (state?.isAsking) state = await note?.resolve("mine");
  if (state?.isUnsaved || state?.isAsking) throw new Error("Your latest changes could not be saved, so nothing was restored.");
}
