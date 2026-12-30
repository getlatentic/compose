import type { ReactNode } from "react";
import { InlineNotification } from "@carbon/react";

import { useWindowDrag } from "../../lib/runtime/useWindowDrag";

export interface FolderPromptProps {
  title: string;
  lead: string;
  /** Why the last folder could not be opened. */
  error: string | null;
  children: ReactNode;
}

/** What a window with no folder shows: a title, and ways to a folder. */
export function FolderPrompt({ title, lead, error, children }: FolderPromptProps) {
  const onWindowDrag = useWindowDrag();
  return (
    <main className="no-workspace" onMouseDown={onWindowDrag}>
      <div className="no-workspace__card">
        <h1 className="no-workspace__title">{title}</h1>
        <p className="no-workspace__lead">{lead}</p>
        {children}
        {error ? (
          <InlineNotification hideCloseButton kind="error" lowContrast title="Could not open folder" subtitle={error} />
        ) : null}
      </div>
    </main>
  );
}
