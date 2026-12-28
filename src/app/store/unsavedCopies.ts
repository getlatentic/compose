import { externalKeepUnsaved } from "../../lib/ipc/externalFilesClient";
import { keepUnsaved } from "../../lib/ipc/filesClient";
import type { Workspace, WorkspaceFileBuffer } from "../workspace/types";

/** The copy of each buffer: it may be asked for more than once, and nothing
 *  may go before the copy is written. A further edit makes a new buffer. */
const copies = new WeakMap<WorkspaceFileBuffer, Promise<void>>();

/** Puts the text of a buffer in a new file beside its note, once. */
export function keepBeside(workspace: Workspace, path: string, buffer: WorkspaceFileBuffer): Promise<void> {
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
