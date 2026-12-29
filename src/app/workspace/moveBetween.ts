import type { WorkspaceCommentThread } from "../../features/comments/commentModel";
import { isAt, movedPath } from "./movePaths";
import { closeWorkspaceFileTab } from "./tabs";
import type { Workspace } from "./types";

/** A note or folder, by the user's folder it is in. */
export interface FilePlace {
  readonly workspaceId: string;
  readonly path: string;
}

/** A move of the note or folder at `from` to another of the user's folders. */
export interface MoveBetween {
  readonly from: FilePlace;
  readonly to: FilePlace;
  readonly timestamp: number;
}

/** The folder it leaves: no row, tab or comment of it stays. */
function without(workspace: Workspace, { from: { path: gone } }: MoveBetween): Workspace {
  const stays = (path: string) => !isAt(path, gone);
  const closed = workspace.openFilePaths.filter((path) => !stays(path)).reduce(closeWorkspaceFileTab, workspace);
  return {
    ...closed,
    comments: closed.comments.filter((comment) => stays(comment.filePath)),
    fileContents: Object.fromEntries(Object.entries(closed.fileContents).filter(([path]) => stays(path))),
    files: closed.files.filter((entry) => stays(entry.relativePath)),
    folders: closed.folders.filter(stays),
  };
}

/** The folder it comes to, with its open tabs and what is typed in them where
 *  the window shows that folder. */
function withMoved(workspace: Workspace, left: Workspace, move: MoveBetween, { shows, follows }: Shown): Workspace {
  const isMoving = (path: string) => isAt(path, move.from.path);
  const now = (path: string) => movedPath(path, move.from.path, move.to.path);
  const files = left.files.filter((entry) => isMoving(entry.relativePath)).map((entry) => ({ ...entry, relativePath: now(entry.relativePath) }));
  const came = new Set(files.map((entry) => entry.relativePath));
  const next: Workspace = {
    ...workspace,
    comments: [...workspace.comments, ...commentsThatMove(left.comments, move)],
    files: [...workspace.files.filter((entry) => !came.has(entry.relativePath)), ...files].sort((a, b) =>
      a.relativePath.localeCompare(b.relativePath),
    ),
    folders: [...new Set([...workspace.folders, ...left.folders.filter(isMoving).map(now)])].sort((a, b) => a.localeCompare(b)),
  };
  if (!shows) return next;
  const open = left.openFilePaths.filter(isMoving).map(now);
  const buffers = Object.entries(left.fileContents).filter(([path]) => isMoving(path));
  return {
    ...next,
    activeFilePath: isMoving(left.activeFilePath) && (follows || !next.activeFilePath) ? now(left.activeFilePath) : next.activeFilePath,
    fileContents: { ...next.fileContents, ...Object.fromEntries(buffers.map(([path, buffer]) => [now(path), buffer])) },
    openFilePaths: [...next.openFilePaths.filter((path) => !open.includes(path)), ...open],
  };
}

/** The comments of what moves, as they are at the new place. */
export function commentsThatMove(comments: readonly WorkspaceCommentThread[], { from, to, timestamp }: MoveBetween): WorkspaceCommentThread[] {
  return comments
    .filter((comment) => isAt(comment.filePath, from.path))
    .map((comment) => ({ ...comment, filePath: movedPath(comment.filePath, from.path, to.path), updatedAt: timestamp }));
}

/** What a window has to do with a move. */
export interface Shown {
  /** It shows the folder the note or folder comes to. */
  readonly shows: boolean;
  /** Its user is in the note that moves, and goes along. */
  readonly follows: boolean;
}

/** Both folders once the move is done. */
export function moveBetween(workspaces: Workspace[], move: MoveBetween, shown: Shown): Workspace[] {
  const left = workspaces.find((item) => item.id === move.from.workspaceId);
  return workspaces.map((item) => {
    if (item.id === move.from.workspaceId) return without(item, move);
    return left && item.id === move.to.workspaceId ? withMoved(item, left, move, shown) : item;
  });
}
