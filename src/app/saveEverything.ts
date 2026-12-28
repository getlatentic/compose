import { saveLargeDocuments } from "../lib/editor/largeDocumentSaves";
import { externalKeepUnsaved } from "../lib/ipc/externalFilesClient";
import { keepUnsaved } from "../lib/ipc/filesClient";
import { within } from "../lib/within";
import type { Workspace, WorkspaceFileBuffer } from "./workspace/types";
import { useWorkspaceStore } from "./workspaceStore";

/** The app goes after five seconds, saved or not. This leaves time for the
 *  copies of what a stuck disk did not take. */
const LONGEST_SAVES_MS = 3000;

/** Writes every unsaved note and every large file on screen, with what was
 *  typed a moment ago, before the app goes. */
export async function saveEverything(): Promise<void> {
  const saves = Promise.all([useWorkspaceStore.getState().saveAllDirtyBuffers(), saveLargeDocuments()]);
  await within(LONGEST_SAVES_MS, saves);
  await keepUnsavedEdits();
}

/** The copy of each buffer kept beside its note: the app may be asked to leave
 *  more than once, and must not go before the copy is written. A further edit
 *  makes a new buffer. */
const copies = new WeakMap<WorkspaceFileBuffer, Promise<void>>();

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

function keepBeside(workspace: Workspace, path: string, buffer: WorkspaceFileBuffer): Promise<void> {
  const begun = copies.get(buffer);
  if (begun) return begun;
  const copy =
    workspace.kind === "loose"
      ? externalKeepUnsaved(path, buffer.content)
      : keepUnsaved(workspace.id, path, buffer.content);
  copies.set(buffer, copy);
  copy.catch(() => copies.delete(buffer));
  return copy;
}
