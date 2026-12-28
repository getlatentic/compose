import { useMemo, type ReactNode } from "react";

import { useUiStore } from "../../app/store/uiStore";
import { markTabSwitchEnd } from "../../lib/perf";
import { CodeMirrorToolbar } from "./CodeMirrorToolbar";
import { PlainTextEditor } from "./PlainTextEditor";
import { registerShownEditor } from "./registerShownEditor";
import type { ShownDocument } from "./useShownDocument";

interface PlainTextDocumentProps {
  readonly note: ShownDocument;
  readonly fileActions: ReactNode;
  readonly exportDialog: ReactNode;
  /** What is typed in `note.content`, while the note has no live copy. */
  readonly onChange: (text: string) => void;
}

/** A plain-text note keeps the file actions but none of the formatting. */
export function PlainTextDocument({ note, fileActions, exportDialog, onChange }: PlainTextDocumentProps) {
  const focusMode = useUiStore((state) => state.focusMode);
  const toolbar = useMemo(() => <CodeMirrorToolbar view={null} mode="source" fileActions={fileActions} />, [fileActions]);
  return (
    <>
      <PlainTextEditor
        document={note.document}
        text={note.content}
        filePath={note.activeFilePath}
        onChange={onChange}
        onFlushReady={registerShownEditor}
        onAfterContentSwap={markTabSwitchEnd}
        toolbar={focusMode ? undefined : toolbar}
      />
      {exportDialog}
    </>
  );
}
