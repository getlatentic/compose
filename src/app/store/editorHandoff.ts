import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { flushActiveEditor } from "../../lib/editor/editorFlush";

/** Save the outgoing focused file before the editor swaps documents — the
 *  no-data-loss dance on close (flush the 500ms editor debounce, then write if
 *  dirty), shared by every way the editor comes to show another file, so they
 *  never drift. `saveActiveFile` captures the focused path synchronously
 *  before its first await, so firing it un-awaited saves the outgoing file in
 *  the background without slowing the switch. */
export function commitOutgoingFile(get: WorkspaceStoreGet, next: { id: string; path: string }) {
  const outgoing = get().focusedWorkspace();
  if (!outgoing?.activeFilePath) {
    return;
  }
  if (outgoing.id === next.id && outgoing.activeFilePath === next.path) {
    return;
  }
  flushActiveEditor();
  if (get().focusedWorkspace()?.fileContents[outgoing.activeFilePath]?.dirty) {
    void get().saveActiveFile({ implicit: true });
  }
}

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
