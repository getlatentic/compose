import type { EditorView } from "@codemirror/view";
import { useCallback, type ReactNode } from "react";

import { useUiStore } from "../../app/store/uiStore";
import { DocumentToolbar } from "./DocumentToolbar";

interface DocumentToolbarInput {
  readonly editorMode: "wysiwyg" | "source";
  readonly fileActions: ReactNode;
  readonly linkTargets: Set<string>;
}

/**
 * The toolbar over a markdown note, ready to hand to the editor: `undefined`
 * in focus mode, which leaves the formatting toolbar out so the editor renders bare.
 */
export function useDocumentToolbar({ editorMode, fileActions, linkTargets }: DocumentToolbarInput) {
  const focusMode = useUiStore((state) => state.focusMode);
  const render = useCallback(
    ({ view }: { view: EditorView }) => <DocumentToolbar view={view} mode={editorMode} fileActions={fileActions} linkTargets={linkTargets} />,
    [editorMode, fileActions, linkTargets],
  );
  return focusMode ? undefined : render;
}
