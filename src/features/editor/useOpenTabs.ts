import { useMemo } from "react";

import { selectLooseWorkspace } from "../../app/store/activeWorkspace";
import type { WorkspaceState } from "../../app/store/types";
import { distinctNames } from "../../app/workspace/folderNames";
import { useWorkspaceStore } from "../../app/workspaceStore";
import type { EditorTab } from "./PaneTabs";

/** The open tabs of each folder the window shows, and after them those of
 *  external files. A tab names its folder only where there are several. */
export function openTabs(state: Pick<WorkspaceState, "folderIds" | "workspaces">): EditorTab[] {
  const isAlone = state.folderIds.length < 2;
  const folders = state.folderIds.flatMap((folderId) => state.workspaces.filter((workspace) => workspace.id === folderId));
  const names = distinctNames(folders);
  const inFolders = folders.flatMap((folder, at) =>
    folder.openFilePaths.map((path) => ({ path, folderId: folder.id, folderName: isAlone ? undefined : names[at] })),
  );
  const loose = selectLooseWorkspace(state);
  return [...inFolders, ...(loose?.openFilePaths ?? []).map((path) => ({ path, folderId: loose!.id }))];
}

/** The same list until a tab opens, closes or moves, so an edit or a save
 *  draws no tab again. */
export function useOpenTabs(): EditorTab[] {
  const key = useWorkspaceStore((state) => JSON.stringify(openTabs(state)));
  return useMemo(() => JSON.parse(key) as EditorTab[], [key]);
}
