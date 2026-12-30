import { useCallback } from "react";

import { useWorkspaceStore } from "../../app/workspaceStore";
import { useFolderNames } from "../workspace/useFolderNames";

/** The file a change is to, by its folder too unless the window shows that one
 *  alone. A click opens it. */
export function ChangedFile({
  className,
  filePath,
  name,
  onOpen,
  workspaceId,
}: {
  className: string;
  filePath: string;
  /** What to call the file; its path otherwise. */
  name?: string;
  onOpen: (path: string, workspaceId?: string) => void;
  workspaceId?: string;
}) {
  const folders = useFolderNames();
  const isAlone = folders.length === 1 && folders[0].id === workspaceId;
  const taken = useWorkspaceStore((state) => state.workspaces.find(({ id }) => id === workspaceId)?.name);
  const folder = isAlone ? undefined : (folders.find(({ id }) => id === workspaceId)?.name ?? taken);
  const open = useCallback(() => onOpen(filePath, workspaceId), [onOpen, filePath, workspaceId]);
  const label = name ?? filePath;
  return (
    <button type="button" className={className} title={filePath} onClick={open}>
      {folder ? `${folder} › ${label}` : label}
    </button>
  );
}
