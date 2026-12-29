import { CodeMirrorMarkdownEditor } from "@latentic/live-markdown";
import { useCallback, type ReactNode } from "react";

import { useUiStore } from "../../app/store/uiStore";
import { useWorkspaceLinkTargets } from "../../app/useWorkspaceLinkTargets";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { openExternalUrl } from "../../lib/links/openExternal";
import { markdownToClipboardHtml } from "../../lib/markdown/markdownToClipboardHtml";
import { markTabSwitchEnd } from "../../lib/perf";
import { reviewMargin } from "../review/reviewExtension";
import { ReviewMargin } from "../review/ReviewMargin";
import { useAgentName, useReviewInputs } from "../review/useReviewInputs";
import { TableCommentComposer } from "./DocumentComments";
import { documentStyle } from "./documentStyle";
import { resolveDisplaySrc } from "./imagePaths";
import { registerShownEditor } from "./registerShownEditor";
import { useDocumentComments } from "./useDocumentComments";
import { useDocumentToolbar } from "./useDocumentToolbar";
import { FormulaPanel } from "../insert/FormulaPanel";
import { HtmlPanel } from "../insert/HtmlPanel";
import { insertExtensions } from "../insert/insertExtension";
import { SlashMenu } from "../insert/SlashMenu";
import { useSaveImageBytes } from "./useSaveImageBytes";
import type { ShownDocument } from "./useShownDocument";

const DOCUMENT_EXTENSIONS = [documentStyle, reviewMargin, ...insertExtensions];

interface MarkdownDocumentProps {
  readonly note: ShownDocument;
  readonly fileActions: ReactNode;
  readonly exportDialog: ReactNode;
  /** What is typed in `note.content`, while the note has no live copy. */
  readonly onChange: (markdown: string) => void;
}

/** A markdown note: the editor with its toolbar and comments, and the review margin beside it. */
export function MarkdownDocument({ note, fileActions, exportDialog, onChange }: MarkdownDocumentProps) {
  const selectFile = useWorkspaceStore((state) => state.selectFile);
  const agentName = useAgentName();
  const editorMode = useUiStore((state) => state.editorMode);
  const linkTargets = useWorkspaceLinkTargets();
  const toolbar = useDocumentToolbar({ editorMode, fileActions, linkTargets });
  const { askAgent, keepComment, tableComment, selectionActions } = useDocumentComments(note.commentsEnabled);
  const saveImageBytes = useSaveImageBytes(note.activeWorkspaceId, note.activeFilePath, note.imageInsertEnabled);
  const navigateToFile = useCallback((path: string) => void selectFile(path), [selectFile]);
  useReviewInputs(note.activeFilePath, agentName);

  return (
    <>
      <CodeMirrorMarkdownEditor
        mode={editorMode}
        extensions={DOCUMENT_EXTENSIONS}
        value={note.content}
        shared={note.document}
        workspaceRoot={note.workspacePath ?? undefined}
        filePath={note.activeFilePath || undefined}
        linkTargets={linkTargets}
        onNavigateToLink={navigateToFile}
        onChange={onChange}
        toolbar={toolbar}
        selectionActions={selectionActions}
        resolveImageSrc={resolveDisplaySrc}
        saveImageBytes={saveImageBytes}
        onOpenExternalUrl={openExternalUrl}
        onCommentOnExcerpt={tableComment.openComment}
        renderClipboardHtml={markdownToClipboardHtml}
        onAfterContentSwap={markTabSwitchEnd}
        onFlushReady={registerShownEditor}
      />
      <SlashMenu />
      <FormulaPanel />
      <HtmlPanel />
      <ReviewMargin agentName={agentName} />
      {exportDialog}
      {tableComment.open ? (
        <TableCommentComposer
          excerpt={tableComment.open.excerpt}
          anchor={tableComment.open.anchor}
          onAsk={askAgent}
          onKeep={keepComment}
          onClose={tableComment.close}
        />
      ) : null}
    </>
  );
}
