import { useCallback, useMemo } from "react";
import { ChatBot, Send } from "@carbon/react/icons";
import { OpenCommentCard, ResolvedCommentCard } from "./CommentCards";
import type { WorkspaceCommentThread } from "./commentModel";
import { partitionComments } from "./commentQueue";
import { useCommentSelection } from "./useCommentSelection";

interface CommentsPanelProps {
  comments: WorkspaceCommentThread[];
  filePath: string;
  onSendComments: (commentIds: string[]) => void;
  onResolveComment: (commentId: string) => void;
  onReopenComment: (commentId: string) => void;
}

/**
 * The comment queue. Comments are created from the editor highlight (the
 * comment bubble's "Queue"); this panel stages them — select some and batch
 * them to the chat, or resolve the ones that are done.
 */
export function CommentsPanel({ comments, filePath, onSendComments, onResolveComment, onReopenComment }: CommentsPanelProps) {
  const { open, resolved } = useMemo(() => partitionComments(comments), [comments]);
  const { selected, toggle, clear } = useCommentSelection(open);
  const sendSelected = useCallback(() => {
    onSendComments([...selected]);
    clear();
  }, [onSendComments, selected, clear]);

  return (
    <aside className="comments-panel" aria-label="Comments">
      <div className="comments-header">
        <div>
          <div className="comments-eyebrow">Comments</div>
          <div className="comments-file">{filePath || "No file selected"}</div>
        </div>
        <span className="comments-count">{open.length}</span>
      </div>

      {open.length > 0 ? (
        <div className="comment-list-header">
          <span>Queue</span>
          {selected.size > 0 ? (
            <button type="button" className="comment-send comment-send--bar" onClick={sendSelected}>
              <ChatBot size={16} />
              Send {selected.size} to chat
              <Send size={16} />
            </button>
          ) : null}
        </div>
      ) : null}

      <div className="comment-list">
        {open.length === 0 ? (
          <div className="comments-empty">
            Highlight text in the editor and choose <strong>Queue</strong> to stage a comment here,
            then batch-send them to the assistant.
          </div>
        ) : (
          open.map((comment) => (
            <OpenCommentCard
              key={comment.id}
              comment={comment}
              selected={selected.has(comment.id)}
              onToggle={toggle}
              onResolve={onResolveComment}
            />
          ))
        )}
      </div>

      {resolved.length > 0 ? (
        <>
          <div className="comment-list-header comment-list-header--resolved">
            <span>Resolved ({resolved.length})</span>
          </div>
          <div className="comment-list">
            {resolved.map((comment) => (
              <ResolvedCommentCard key={comment.id} comment={comment} onReopen={onReopenComment} />
            ))}
          </div>
        </>
      ) : null}
    </aside>
  );
}
