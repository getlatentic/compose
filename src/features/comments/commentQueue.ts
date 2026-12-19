import type { WorkspaceCommentThread } from "./commentModel";

export interface CommentQueue {
  open: WorkspaceCommentThread[];
  resolved: WorkspaceCommentThread[];
}

/** The comments still waiting, and the ones already done, each in the order given. */
export function partitionComments(comments: readonly WorkspaceCommentThread[]): CommentQueue {
  return {
    open: comments.filter((comment) => comment.status === "open"),
    resolved: comments.filter((comment) => comment.status === "resolved"),
  };
}

/** `selected` without the ids of comments that are gone or no longer open; the same set when none dropped. */
export function pruneSelection(selected: ReadonlySet<string>, open: readonly WorkspaceCommentThread[]): ReadonlySet<string> {
  const live = new Set(open.map((comment) => comment.id));
  const kept = new Set([...selected].filter((id) => live.has(id)));
  return kept.size === selected.size ? selected : kept;
}

/** `selected` with `id` taken out if it was in, put in if it was not. */
export function toggleId(selected: ReadonlySet<string>, id: string): ReadonlySet<string> {
  const next = new Set(selected);
  if (!next.delete(id)) next.add(id);
  return next;
}
