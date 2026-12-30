import { useCallback, useEffect, useRef } from "react";

import { useWorkspaceStore } from "../../app/workspaceStore";

/**
 * The editor's `onChange` for the text a launch painted, which has no live copy
 * for a moment. It is bound to the file the editor is showing: on a switch the
 * editor first hands over the last edits of the file it is leaving, and by then
 * the store's active file is the new one. The effect here runs after the
 * editor's own, so the hand-over still finds the file it left.
 */
export function usePaintedFileTyping(workspaceId: string, path: string): (markdown: string) => void {
  const typeInPaintedFile = useWorkspaceStore((state) => state.typeInPaintedFile);
  const shown = useRef({ workspaceId, path });
  useEffect(() => {
    shown.current = { workspaceId, path };
  }, [workspaceId, path]);
  return useCallback(
    (markdown) => typeInPaintedFile(shown.current.workspaceId, shown.current.path, markdown),
    [typeInPaintedFile],
  );
}
