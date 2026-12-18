import type { EditorView } from "@codemirror/view";
import { pickImageFileForCaret } from "@latentic/live-markdown";
import { useCallback, type ReactNode } from "react";

import { CodeMirrorToolbar } from "./CodeMirrorToolbar";

interface DocumentToolbarProps {
  readonly view: EditorView;
  readonly mode: "wysiwyg" | "source";
  readonly fileActions: ReactNode;
  readonly linkTargets: Set<string>;
}

/** Compose's toolbar over the note; Insert image runs the editor's own picker on the live view. */
export function DocumentToolbar({ view, mode, fileActions, linkTargets }: DocumentToolbarProps) {
  const insertImage = useCallback(() => pickImageFileForCaret(view), [view]);
  return <CodeMirrorToolbar view={view} mode={mode} fileActions={fileActions} linkTargets={linkTargets} onInsertImage={insertImage} />;
}
