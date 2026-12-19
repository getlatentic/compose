import { useMemo, type ReactNode } from "react";

import { useUiStore } from "../../app/store/uiStore";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { ReviewChangesButton } from "../review/ReviewChangesButton";
import { EditorFileActions, type DocumentExportFormat } from "./EditorFileActions";

interface FileActionsInput {
  readonly plainText: boolean;
  readonly commentsEnabled: boolean;
  readonly commentCount: number;
  readonly onExport: (format: DocumentExportFormat) => void;
  readonly onShowVersionHistory?: () => void;
}

/**
 * The note's own actions, beside the formatting: save, history, export,
 * comments and chat. Built once per change of these, not per keystroke, so
 * the editor's toolbar memo holds.
 */
export function useFileActions({ plainText, commentsEnabled, commentCount, onExport, onShowVersionHistory }: FileActionsInput): ReactNode {
  const saveActiveFile = useWorkspaceStore((state) => state.saveActiveFile);
  const commentsOpen = useUiStore((state) => state.commentsOpen);
  const chatOpen = useUiStore((state) => state.chatOpen);
  const toggleComments = useUiStore((state) => state.toggleComments);
  const toggleChat = useUiStore((state) => state.toggleChat);
  return useMemo(
    () => (
      <>
        <EditorFileActions
          onSave={saveActiveFile}
          onShowVersionHistory={onShowVersionHistory}
          onExport={onExport}
          markdownExport={!plainText}
          onToggleComments={commentsEnabled ? toggleComments : undefined}
          commentsOpen={commentsOpen}
          commentCount={commentCount}
          onToggleChat={toggleChat}
          chatOpen={chatOpen}
        />
        {plainText ? null : <ReviewChangesButton />}
      </>
    ),
    [saveActiveFile, onShowVersionHistory, onExport, plainText, toggleComments, commentsOpen, commentCount, toggleChat, chatOpen, commentsEnabled],
  );
}
