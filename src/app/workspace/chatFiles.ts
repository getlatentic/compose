import { createContextId } from "./chatContext";
import type { Workspace, WorkspaceContextItem, WorkspaceFileContextItem } from "./types";

/**
 * The files attached to chats, by the folder each is in. A window shows several
 * folders, so a chat of one can hold a note of another.
 */

/** A file a chat can be given. */
export interface ChatFile {
  readonly workspaceId: string;
  readonly path: string;
}

/** The file as one key, for a map. */
export const fileKey = ({ workspaceId, path }: ChatFile): string => `${workspaceId}\n${path}`;

/** An external file or a spilled paste: its full path names it, in no folder. */
export const isOutside = (path: string): boolean => path.startsWith("/");

export function isSameFile(one: ChatFile, other: ChatFile): boolean {
  return one.path === other.path && (isOutside(one.path) || one.workspaceId === other.workspaceId);
}

export function hasFile(items: readonly WorkspaceContextItem[], file: ChatFile): boolean {
  return items.some((item) => item.kind === "file" && isSameFile(item, file));
}

/** Why the agent may not get at an attached file: it is not on disk now, or the
 *  window shows its folder no more. */
export type FileProblem = "missing" | "folderNotShown";

/** What the window shows, to judge a chat's files by. */
export interface ShownFiles {
  readonly workspaces: readonly Workspace[];
  readonly folderIds: readonly string[];
}

function problemOf(item: WorkspaceFileContextItem, chatFolderId: string, shown: ShownFiles): FileProblem | null {
  const isListed = (workspace: Workspace | undefined) => workspace?.files.some((entry) => entry.relativePath === item.path) ?? false;
  if (item.origin === "external") {
    return isListed(shown.workspaces.find((workspace) => workspace.kind === "loose")) ? null : "missing";
  }
  if (isOutside(item.path)) return null;
  if (item.workspaceId !== chatFolderId && !shown.folderIds.includes(item.workspaceId)) return "folderNotShown";
  const folder = shown.workspaces.find((workspace) => workspace.id === item.workspaceId);
  // Until the folder is read, its list says nothing.
  return folder?.scanState !== "ready" || isListed(folder) ? null : "missing";
}

/** The attached files with a problem, by the item's id. Each stays attached: the
 *  user put it there, and it may come back. */
export function fileProblems(
  items: readonly WorkspaceContextItem[],
  chatFolderId: string,
  shown: ShownFiles,
): Record<string, FileProblem> {
  const problems: Record<string, FileProblem> = {};
  for (const item of items) {
    const problem = item.kind === "file" ? problemOf(item, chatFolderId, shown) : null;
    if (problem) problems[item.id] = problem;
  }
  return problems;
}

function withItems(workspaces: Workspace[], change: (items: WorkspaceContextItem[]) => WorkspaceContextItem[]): Workspace[] {
  return workspaces.map((workspace) => {
    const { contextItems } = workspace.chatThread;
    const next = change(contextItems);
    const isSame = next.length === contextItems.length && next.every((item, index) => item === contextItems[index]);
    return isSame ? workspace : { ...workspace, chatThread: { ...workspace.chatThread, contextItems: next } };
  });
}

/** Takes the deleted files of a folder out of every chat. What a comment quoted stays. */
export function removeFromChats(workspaces: Workspace[], folderId: string, isGone: (path: string) => boolean): Workspace[] {
  return withItems(workspaces, (items) =>
    items.filter((item) => !(item.kind === "file" && item.workspaceId === folderId && isGone(item.path))),
  );
}

/** Names the moved files by where they are now, in every chat. `moved` gives back
 *  a file that stays as it is. */
export function moveInChats(workspaces: Workspace[], moved: (file: ChatFile) => ChatFile): Workspace[] {
  return withItems(workspaces, (items) =>
    items.map((item) => {
      const { workspaceId, path } = moved(item);
      if (path === item.path && workspaceId === item.workspaceId) return item;
      if (item.kind === "comment") return { ...item, filePath: path, path, workspaceId };
      return { ...item, id: createContextId(workspaceId, path), label: path, path, workspaceId };
    }),
  );
}
