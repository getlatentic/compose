import type { EditorView } from "@codemirror/view";
import { useCallback, type ReactNode } from "react";

import { useUiStore } from "../../app/store/uiStore";
import { useWorkspaceLinkTargets } from "../../app/useWorkspaceLinkTargets";
import { DocumentToolbar } from "./DocumentToolbar";

/**
 * The toolbar over a markdown note, ready to hand to the editor: `undefined`
 * in focus mode, which leaves the formatting toolbar out so the editor renders
 * bare. The editor mode and the link targets come back too, since the editor
 * and its toolbar both read them.
 */
export function useDocumentToolbar(fileActions: ReactNode) {
  const editorMode = useUiStore((state) => state.editorMode);
  const focusMode = useUiStore((state) => state.focusMode);
  const linkTargets = useWorkspaceLinkTargets();
  const render = useCallback(
    ({ view }: { view: EditorView }) => <DocumentToolbar view={view} mode={editorMode} fileActions={fileActions} linkTargets={linkTargets} />,
    [editorMode, fileActions, linkTargets],
  );
  return { editorMode, linkTargets, toolbar: focusMode ? undefined : render };
}
