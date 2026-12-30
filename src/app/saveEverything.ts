import { saveLargeDocuments } from "../lib/editor/largeDocumentSaves";
import { within } from "../lib/within";
import { useWorkspaceStore } from "./workspaceStore";

/** Less than the five seconds `quit.rs` waits. */
const LONGEST_SAVES_MS = 3000;

/** Writes every unsaved note and every large file on screen, with what was
 *  typed a moment ago, before the app goes. A note that cannot be saved is put
 *  in a new file beside it as the app quits (`live_notes::save_for_quit`). */
export async function saveEverything(): Promise<void> {
  // Twice: more may be typed while a slow disk takes the first.
  await within(LONGEST_SAVES_MS, saveAll().then(saveAll));
}

async function saveAll(): Promise<void> {
  await Promise.all([useWorkspaceStore.getState().saveAllDirtyBuffers(), saveLargeDocuments()]);
}
