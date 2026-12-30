import { Button } from "@carbon/react";
import { Folder } from "@carbon/react/icons";

import { FolderPrompt } from "./FolderPrompt";
import { useWorkspaceActions } from "./useWorkspaceActions";

/** The first screen of someone who has no folder in the list. */
export function NoWorkspaceWelcome() {
  const { openFolder, openSample, busy, error, canOpenNativeFolder } = useWorkspaceActions();

  return (
    <FolderPrompt
      title="Welcome to Compose"
      lead="Open a local folder of Markdown files and start writing with your AI assistant. Your files stay on your device."
      error={error}
    >
      <div className="no-workspace__cta">
        <Button kind="primary" size="lg" renderIcon={Folder} disabled={busy} onClick={openFolder}>
          Open a folder
        </Button>
        {!canOpenNativeFolder ? (
          <Button kind="tertiary" size="lg" disabled={busy} onClick={openSample}>
            Use sample workspace
          </Button>
        ) : null}
      </div>
    </FolderPrompt>
  );
}
