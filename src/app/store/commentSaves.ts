import type { WorkspaceCommentThread } from "../../features/comments/commentModel";
import { showErrorToast } from "../../features/toast/toastStore";
import { changeWorkspaceComments, loadWorkspaceComments } from "../../lib/ipc/commentsClient";
import { commentChanges, hasChanges, withChanges } from "../workspace/commentChanges";
import { commentsThatMove, type MoveBetween } from "../workspace/moveBetween";
import { isAt, moveWorkspacePaths } from "../workspace/movePaths";
import { errorMessage, updateWorkspace } from "./internals";
import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";

/**
 * Saving a folder's comments, which another window may change too: only what
 * this one changed is sent, and what the other did is read again.
 */

/** Each folder's comments as this window last read or saved them. */
const stored = new Map<string, WorkspaceCommentThread[]>();

/** The last piece of work with each folder's comments. */
const turns = new Map<string, Promise<unknown>>();

/** One piece of work at a time, so that a read never comes between a save and
 *  its note in `stored`. */
function inCommentTurn<T>(workspaceId: string, work: () => Promise<T>): Promise<T> {
  const working = (turns.get(workspaceId) ?? Promise.resolve()).then(work);
  turns.set(workspaceId, working.catch(() => undefined));
  return working;
}

function commentsOf(get: WorkspaceStoreGet, workspaceId: string): WorkspaceCommentThread[] | null {
  // Outside files carry no comments.
  return get().workspaces.find((item) => item.id === workspaceId && item.kind !== "loose")?.comments ?? null;
}

const unsavedIn = (workspaceId: string, comments: WorkspaceCommentThread[]) => commentChanges(stored.get(workspaceId) ?? [], comments);

/** Saves the comments that changed. A failed save goes again with the next. */
export function persistComments(get: WorkspaceStoreGet, workspaceId: string): void {
  void inCommentTurn(workspaceId, async () => {
    const comments = commentsOf(get, workspaceId);
    if (!comments) return;
    const changes = unsavedIn(workspaceId, comments);
    if (!hasChanges(changes)) return;
    await changeWorkspaceComments(workspaceId, changes);
    stored.set(workspaceId, comments);
  }).catch((error: unknown) => showErrorToast(errorMessage(error, "Could not persist comment metadata")));
}

/** Reads the folder's comments. Those changed here and not saved yet stay as
 *  they are. */
export function readComments(set: WorkspaceStoreSet, get: WorkspaceStoreGet, workspaceId: string): Promise<void> {
  return inCommentTurn(workspaceId, async () => {
    const read = await loadWorkspaceComments(workspaceId);
    const comments = commentsOf(get, workspaceId);
    if (!comments) return;
    const changes = unsavedIn(workspaceId, comments);
    stored.set(workspaceId, read);
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspaceId, (item) => ({ ...item, comments: withChanges(read, changes) })),
    }));
  });
}

/** Another window moved a note or folder, and its comments are stored at the
 *  new path already: there is nothing of it to save. */
export function commentsMovedElsewhere(get: WorkspaceStoreGet, workspaceId: string, from: string, to: string, timestamp: number): void {
  const workspace = get().workspaces.find((item) => item.id === workspaceId);
  const before = stored.get(workspaceId);
  if (workspace && before) {
    stored.set(workspaceId, moveWorkspacePaths({ ...workspace, comments: before }, from, to, timestamp).comments);
  }
}

/** The comments of what moved to another folder went there with it: there is
 *  nothing of it to save in either. */
export function commentsMovedBetween(move: MoveBetween): void {
  const left = stored.get(move.from.workspaceId) ?? [];
  const came = stored.get(move.to.workspaceId);
  stored.set(move.from.workspaceId, left.filter((comment) => !isAt(comment.filePath, move.from.path)));
  // Not read yet, they all are when it is.
  if (came) stored.set(move.to.workspaceId, [...came, ...commentsThatMove(left, move)]);
}

/** Once the comments of the folder that are to be saved are. */
export async function commentsSaved(workspaceId: string): Promise<void> {
  await turns.get(workspaceId);
}
