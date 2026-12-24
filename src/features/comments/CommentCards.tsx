import { memo, useCallback } from "react";
import { Checkmark, Undo, WarningAlt } from "@carbon/react/icons";
import type { AnchorResolutionState, WorkspaceCommentThread } from "./commentModel";

/** Plain-English label for an anchor that no longer sits exactly on its text. */
const RESOLUTION_LABEL: Record<Exclude<AnchorResolutionState, "resolved">, string> = {
  collapsed: "collapsed",
  contracted: "shortened",
  expanded: "expanded",
  moved: "moved",
  orphaned: "text deleted",
  replaced: "text changed",
  truncatedEnd: "end trimmed",
  truncatedStart: "start trimmed",
};

interface OpenCommentCardProps {
  comment: WorkspaceCommentThread;
  selected: boolean;
  onToggle: (id: string) => void;
  onResolve: (id: string) => void;
}

/** A comment waiting in the queue: tick it to send, or mark it done. */
export const OpenCommentCard = memo(function OpenCommentCard({ comment, selected, onToggle, onResolve }: OpenCommentCardProps) {
  const { resolution } = comment.anchor;
  const toggle = useCallback(() => onToggle(comment.id), [onToggle, comment.id]);
  const resolve = useCallback(() => onResolve(comment.id), [onResolve, comment.id]);
  return (
    <article className="comment-card">
      <div className="comment-card__meta">
        <label className="comment-card__select">
          <input type="checkbox" checked={selected} disabled={resolution === "orphaned"} onChange={toggle} />
          <span>Select</span>
        </label>
        <div className="comment-card__actions">
          {resolution === "resolved" ? null : (
            <span className="comment-card__state">
              <WarningAlt size={14} />
              {RESOLUTION_LABEL[resolution]}
            </span>
          )}
          <button type="button" className="comment-resolve" onClick={resolve}>
            <Checkmark size={14} />
            Resolve
          </button>
        </div>
      </div>
      <blockquote>{comment.anchor.selectedText}</blockquote>
      <p>{comment.body}</p>
    </article>
  );
});

interface ResolvedCommentCardProps {
  comment: WorkspaceCommentThread;
  onReopen: (id: string) => void;
}

/** A comment that is done, which can be put back in the queue. */
export const ResolvedCommentCard = memo(function ResolvedCommentCard({ comment, onReopen }: ResolvedCommentCardProps) {
  const reopen = useCallback(() => onReopen(comment.id), [onReopen, comment.id]);
  return (
    <article className="comment-card comment-card--resolved">
      <div className="comment-card__meta">
        <span className="comment-card__resolved-label">
          <Checkmark size={14} />
          Resolved
        </span>
        <button type="button" className="comment-resolve" onClick={reopen}>
          <Undo size={14} />
          Reopen
        </button>
      </div>
      <blockquote>{comment.anchor.selectedText}</blockquote>
      <p>{comment.body}</p>
    </article>
  );
});
