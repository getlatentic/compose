import {
  readFile as readFileIpc,
  writeFile as writeFileIpc,
} from "../../lib/ipc/filesClient";
import { externalReadFile, externalWriteFile } from "../../lib/ipc/externalFilesClient";
import type { Workspace, WorkspaceFileBuffer } from "../workspace/types";

/** Read a file's content, routed by its container: external files (the loose
 *  workspace) read by absolute path; workspace files by `(id, relative)`. */
export function readFileFor(workspace: Workspace, path: string) {
  return workspace.kind === "loose" ? externalReadFile(path) : readFileIpc(workspace.id, path);
}

/** Write a buffer, routed the same way. External writes carry the same
 *  conflict expectation; comment position changes are workspace-only. */
export function writeBufferFor(workspace: Workspace, path: string, buffer: WorkspaceFileBuffer) {
  const expected = buffer.conflict ? null : buffer.lastModifiedMs;
  return workspace.kind === "loose"
    ? externalWriteFile(path, buffer.content, expected)
    : writeFileIpc(workspace.id, path, buffer.content, expected, buffer.pendingChanges);
}
