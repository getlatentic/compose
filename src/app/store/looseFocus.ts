import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";

/** After a loose tab closes: if the loose area lost its active file while
 *  focused, hand the editor back to the workspace. */
export function settleLooseFocus(set: WorkspaceStoreSet, get: WorkspaceStoreGet) {
  if (
    get().focusedArea === "loose" &&
    !get().workspaces.find((item) => item.kind === "loose")?.activeFilePath
  ) {
    set({ focusedArea: "workspace" });
  }
}
