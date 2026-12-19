import type { EditorSelectionSnapshot } from "@latentic/live-markdown";
import { useCallback } from "react";

import { CommentBubble } from "./CommentBubble";
import { useSelectionComments, useTableComment } from "./DocumentComments";

/**
 * Commenting on a markdown note: the bubble over a selection and the composer
 * for a table excerpt. Both report to the same two actions, asking the agent
 * and keeping a comment. An external file gets no bubble: comments and agent
 * context belong to a workspace.
 */
export function useDocumentComments(commentsEnabled: boolean) {
  const { askAgent, keepComment } = useSelectionComments();
  const tableComment = useTableComment(commentsEnabled);
  const selectionActions = useCallback(
    ({ selection, dismiss }: { selection: EditorSelectionSnapshot | null; dismiss: () => void }) =>
      commentsEnabled ? (
        <CommentBubble hasEditor selection={selection} dismissSelection={dismiss} onSendToChat={askAgent} onQueueComment={keepComment} />
      ) : null,
    [askAgent, keepComment, commentsEnabled],
  );
  return { askAgent, keepComment, tableComment, selectionActions };
}
