import { moveWorkspaceComments } from "./comments";
import type { Workspace, WorkspaceFileBuffer } from "./types";

/** Whether `path` is `place`, a note or folder, or in it. */
export function isAt(path: string, place: string): boolean {
  return path === place || path.startsWith(`${place}/`);
}

/** Where `path` is once `from` (a note or a folder) is at `to`. */
export function movedPath(path: string, from: string, to: string): string {
  if (path === from) {
    return to;
  }
  return path.startsWith(`${from}/`) ? `${to}${path.slice(from.length)}` : path;
}

function moveBuffers(
  contents: Record<string, WorkspaceFileBuffer>,
  from: string,
  to: string,
): Record<string, WorkspaceFileBuffer> {
  const moved: Record<string, WorkspaceFileBuffer> = {};
  for (const [path, buffer] of Object.entries(contents)) {
    moved[movedPath(path, from, to)] = buffer;
  }
  return moved;
}

/** The workspace once the note or folder at `from` is at `to`: the tree, the
 *  open tabs with their unsaved text, and the comments on the moved notes. */
export function moveWorkspacePaths(workspace: Workspace, from: string, to: string, timestamp: number): Workspace {
  const move = (path: string) => movedPath(path, from, to);
  let moved: Workspace = {
    ...workspace,
    activeFilePath: move(workspace.activeFilePath),
    fileContents: moveBuffers(workspace.fileContents, from, to),
    files: workspace.files
      .map((entry) => ({ ...entry, relativePath: move(entry.relativePath) }))
      .sort((a, b) => a.relativePath.localeCompare(b.relativePath)),
    folders: workspace.folders.map(move).sort((a, b) => a.localeCompare(b)),
    openFilePaths: workspace.openFilePaths.map(move),
  };
  const paths = new Set([from, ...workspace.files.map((entry) => entry.relativePath)]);
  for (const relativePath of paths) {
    const target = move(relativePath);
    if (target !== relativePath) {
      moved = moveWorkspaceComments(moved, relativePath, target, timestamp);
    }
  }
  return moved;
}
