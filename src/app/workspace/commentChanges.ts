import type { WorkspaceCommentThread } from "../../features/comments/commentModel";

export interface CommentChanges {
  /** New ones, and those that are not as they were. */
  changed: WorkspaceCommentThread[];
  /** Ids. */
  removed: string[];
}

const isSame = (a: WorkspaceCommentThread, b: WorkspaceCommentThread) => a === b || JSON.stringify(a) === JSON.stringify(b);

export function commentChanges(before: WorkspaceCommentThread[], after: WorkspaceCommentThread[]): CommentChanges {
  const earlier = new Map(before.map((comment) => [comment.id, comment]));
  const left = new Set(after.map((comment) => comment.id));
  return {
    changed: after.filter((comment) => {
      const was = earlier.get(comment.id);
      return !was || !isSame(was, comment);
    }),
    removed: before.filter((comment) => !left.has(comment.id)).map((comment) => comment.id),
  };
}

export function hasChanges({ changed, removed }: CommentChanges): boolean {
  return changed.length > 0 || removed.length > 0;
}

/** `comments` with the changes made to them. */
export function withChanges(comments: WorkspaceCommentThread[], { changed, removed }: CommentChanges): WorkspaceCommentThread[] {
  const gone = new Set(removed);
  const known = new Set(comments.map((comment) => comment.id));
  const latest = new Map(changed.map((comment) => [comment.id, comment]));
  return [
    ...comments.filter((comment) => !gone.has(comment.id)).map((comment) => latest.get(comment.id) ?? comment),
    ...changed.filter((comment) => !known.has(comment.id)),
  ];
}
