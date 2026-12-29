import { saveLargeDocuments } from "../../lib/editor/largeDocumentSaves";
import type { WorkspaceStoreGet } from "./types";

/** Puts what is typed in open notes and large files in the files, where the
 *  assistant reads it and a change of its is compared with it. */
export async function saveTypedText(get: WorkspaceStoreGet): Promise<void> {
  await Promise.all([get().saveAllDirtyBuffers(), saveLargeDocuments()]);
}
