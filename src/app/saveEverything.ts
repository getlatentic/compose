import { saveLargeDocuments } from "../lib/editor/largeDocumentSaves";
import { useWorkspaceStore } from "./workspaceStore";

/** Writes every unsaved note and every large file on screen, with what was
 *  typed a moment ago, before the app goes. */
export async function saveEverything(): Promise<void> {
  await Promise.all([useWorkspaceStore.getState().saveAllDirtyBuffers(), saveLargeDocuments()]);
}
