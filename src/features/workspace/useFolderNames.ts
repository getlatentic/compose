import { useMemo } from "react";
import { useShallow } from "zustand/react/shallow";

import { distinctNames } from "../../app/workspace/folderNames";
import { useWorkspaceStore } from "../../app/workspaceStore";

export interface NamedFolder {
  readonly id: string;
  readonly name: string;
}

/** The folders the window shows, by name: the same list until one changes. */
export function useFolderNames(): readonly NamedFolder[] {
  const ids = useWorkspaceStore((state) => state.folderIds);
  const names = useWorkspaceStore(
    useShallow((state) =>
      distinctNames(ids.map((id) => state.workspaces.find((workspace) => workspace.id === id) ?? { name: "", path: "" })),
    ),
  );
  return useMemo(() => ids.map((id, at) => ({ id, name: names[at] })), [ids, names]);
}
