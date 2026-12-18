import { useEffect } from "react";

import { useWorkspaceStore } from "../../app/workspaceStore";

/**
 * How long after the last edit the active file is auto-written to disk. Stacks
 * on the editor's own 500ms buffer debounce, so a disk write lands ~1.5s after
 * you stop typing — frequent enough that edits are safe, rare enough not to
 * thrash the filesystem.
 */
const AUTOSAVE_TO_DISK_MS = 1000;

/**
 * Write the note to disk a second after the last change. `saveActiveFile`
 * flushes the editor first, so this saves exactly what is on screen; once
 * saved the note is no longer dirty and nothing more is scheduled.
 */
export function useAutosave(content: string, dirty: boolean) {
  const saveActiveFile = useWorkspaceStore((state) => state.saveActiveFile);
  useEffect(() => {
    if (!dirty) return;
    const timer = window.setTimeout(() => void saveActiveFile({ implicit: true }), AUTOSAVE_TO_DISK_MS);
    return () => window.clearTimeout(timer);
  }, [content, dirty, saveActiveFile]);
}
