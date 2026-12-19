import { useCallback, useEffect, useState } from "react";

import type { WorkspaceCommentThread } from "./commentModel";
import { pruneSelection, toggleId } from "./commentQueue";

/** Which open comments are ticked to go to the chat; a comment that is resolved or gone is unticked. */
export function useCommentSelection(open: readonly WorkspaceCommentThread[]) {
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  useEffect(() => setSelected((previous) => pruneSelection(previous, open)), [open]);
  const toggle = useCallback((id: string) => setSelected((previous) => toggleId(previous, id)), []);
  const clear = useCallback(() => setSelected(new Set()), []);
  return { selected, toggle, clear };
}
