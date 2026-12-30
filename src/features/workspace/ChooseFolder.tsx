import { useCallback } from "react";
import { Folder } from "@carbon/react/icons";

import type { WorkspaceRecord } from "../../lib/ipc/workspaceClient";
import { tildePath } from "../../lib/workspace/displayPath";
import { FolderPrompt } from "./FolderPrompt";
import { useFoldersElsewhere } from "./useFoldersElsewhere";
import { useWorkspaceActions } from "./useWorkspaceActions";

/** A new window, which shows the folder picked here. */
export function ChooseFolder() {
  const { recent, openWorkspace, openFolder, busy, error } = useWorkspaceActions();
  const elsewhere = useFoldersElsewhere(recent);

  return (
    <FolderPrompt title="Choose a folder" lead="This window will show the folder you pick." error={error}>
      <ul className="no-workspace__recent-list">
        {recent.map((folder) => (
          <FolderRow key={folder.id} folder={folder} isOpenElsewhere={elsewhere.includes(folder.id)} onPick={openWorkspace} />
        ))}
      </ul>
      <div className="no-workspace__cta">
        <button type="button" className="no-workspace__other" disabled={busy} onClick={openFolder}>
          <Folder size={16} aria-hidden />
          Open another folder…
        </button>
      </div>
    </FolderPrompt>
  );
}

interface FolderRowProps {
  folder: WorkspaceRecord;
  isOpenElsewhere: boolean;
  onPick: (id: string) => void;
}

function FolderRow({ folder, isOpenElsewhere, onPick }: FolderRowProps) {
  const { id, name, path } = folder;
  const pick = useCallback(() => onPick(id), [id, onPick]);
  return (
    <li className="no-workspace__recent-row">
      <button type="button" className="no-workspace__recent-open" title={path} onClick={pick}>
        <Folder size={16} className="no-workspace__recent-icon" aria-hidden />
        <span className="no-workspace__recent-meta">
          <strong>{name}</strong>
          <span>{tildePath(path)}</span>
        </span>
        {isOpenElsewhere ? <span className="no-workspace__recent-elsewhere">Open in another window</span> : null}
      </button>
    </li>
  );
}
