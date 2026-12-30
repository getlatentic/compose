import { externalKeepUnsaved } from "../../lib/ipc/externalFilesClient";
import type { WorkspaceFileBuffer } from "../workspace/types";

/** The copy of each buffer: it may be asked for more than once, and nothing
 *  may go before the copy is written. A further edit makes a new buffer. */
const copies = new WeakMap<WorkspaceFileBuffer, Promise<void>>();

/** Puts the text of an external file's buffer in a new file beside it, once. */
export function keepBeside(path: string, buffer: WorkspaceFileBuffer): Promise<void> {
  const begun = copies.get(buffer);
  if (begun) return begun;
  const copy = externalKeepUnsaved(path, buffer.content);
  copies.set(buffer, copy);
  copy.catch(() => copies.delete(buffer));
  return copy;
}
