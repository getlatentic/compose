import { selectFocusedWorkspace } from "./activeWorkspace";
import { largeFileKey } from "./internals";
import type { WorkspaceState } from "./types";

/**
 * How many times the active file was refused as not UTF-8: 0 when it was not,
 * or when it has a buffer, as a new note does that takes a refused one's name.
 */
export function selectActiveRefusals(state: WorkspaceState): number {
  const workspace = selectFocusedWorkspace(state);
  if (!workspace?.activeFilePath || workspace.fileContents[workspace.activeFilePath]) return 0;
  return state.notUtf8Files[largeFileKey(workspace.id, workspace.activeFilePath)] ?? 0;
}
