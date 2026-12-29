import { useState } from "react";
import { useShallow } from "zustand/react/shallow";

import type { Workspace } from "../../app/workspace/types";
import { useWorkspaceStore } from "../../app/workspaceStore";
import type { ShownFolder } from "./shownRows";

/**
 * The window's folders, each the same object until something the tree draws
 * changes. A save gives the note's entry a new time and size, and so the folder
 * a new list, but no other name.
 */
export function useTreeFolders(): ShownFolder[] {
  const [read] = useState(shownFolderReader);
  return useWorkspaceStore(
    useShallow((state) =>
      state.folderIds.flatMap((id) => {
        const workspace = state.workspaces.find((item) => item.id === id);
        return workspace ? [read(workspace)] : [];
      }),
    ),
  );
}

export function shownFolderReader(): (workspace: Workspace) => ShownFolder {
  const last = new Map<string, { of: Workspace; shown: ShownFolder }>();
  return (workspace) => {
    const before = last.get(workspace.id);
    if (before?.of === workspace) return before.shown;
    const next = shownFolder(workspace);
    const shown = before && isSame(before.shown, before.of, next, workspace) ? before.shown : next;
    last.set(workspace.id, { of: workspace, shown });
    return shown;
  };
}

function shownFolder({ id, name, path, files, folders, scanState }: Workspace): ShownFolder {
  const scan = scanState === "ready" ? "done" : scanState === "failed" ? "failed" : "scanning";
  return { id, name, path, files, folders, scan };
}

function isSame(one: ShownFolder, was: Workspace, other: ShownFolder, now: Workspace): boolean {
  return (
    one.name === other.name &&
    one.path === other.path &&
    one.scan === other.scan &&
    one.folders === other.folders &&
    (was.files === now.files || haveSamePaths(one.files, other.files))
  );
}

function haveSamePaths(one: ShownFolder["files"], other: ShownFolder["files"]): boolean {
  return one.length === other.length && one.every((file, index) => file.relativePath === other[index].relativePath);
}
