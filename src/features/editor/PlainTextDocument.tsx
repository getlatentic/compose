import { useMemo, type ReactNode } from "react";

import { useUiStore } from "../../app/store/uiStore";
import { registerActiveEditorFlush } from "../../lib/editor/editorFlush";
import { markTabSwitchEnd } from "../../lib/perf";
import { CodeMirrorToolbar } from "./CodeMirrorToolbar";
import { PlainTextEditor } from "./PlainTextEditor";
import type { ShownDocument } from "./useShownDocument";
import type { ShownFileUpdate } from "./useShownFileUpdate";

interface PlainTextDocumentProps {
  readonly note: ShownDocument;
  readonly fileActions: ReactNode;
  readonly exportDialog: ReactNode;
  readonly onChange: ShownFileUpdate;
}

/** A plain-text note keeps the file actions but none of the formatting. */
export function PlainTextDocument({ note, fileActions, exportDialog, onChange }: PlainTextDocumentProps) {
  const focusMode = useUiStore((state) => state.focusMode);
  const toolbar = useMemo(() => <CodeMirrorToolbar view={null} mode="source" fileActions={fileActions} />, [fileActions]);
  return (
    <>
      <PlainTextEditor
        key={note.activeFilePath}
        value={note.content}
        onChange={onChange}
        onFlushReady={registerActiveEditorFlush}
        onAfterContentSwap={markTabSwitchEnd}
        toolbar={focusMode ? undefined : toolbar}
      />
      {exportDialog}
    </>
  );
}
