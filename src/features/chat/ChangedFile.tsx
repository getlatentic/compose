import { useCallback } from "react";

import { useFolderNames } from "../workspace/useFolderNames";

/** The file a change is to, by its folder too where the window shows several.
 *  A click opens it. */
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
  const folder = folders.length > 1 ? folders.find(({ id }) => id === workspaceId)?.name : undefined;
  const open = useCallback(() => onOpen(filePath, workspaceId), [onOpen, filePath, workspaceId]);
  const label = name ?? filePath;
  return (
    <button type="button" className={className} title={filePath} onClick={open}>
      {folder ? `${folder} › ${label}` : label}
    </button>
  );
}
