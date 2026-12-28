import { refreshShownNote } from "../../app/store/openNotes";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { registerActiveEditorFlush } from "../../lib/editor/editorFlush";

/** The editor on screen, or `null` when it goes. Its flush also puts what is
 *  typed so far in the store, for the caller that reads it next. */
export function registerShownEditor(flush: (() => void) | null): void {
  registerActiveEditorFlush(
    flush &&
      (() => {
        flush();
        refreshShownNote(useWorkspaceStore.getState);
      }),
  );
}
