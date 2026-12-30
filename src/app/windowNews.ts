import type { WindowNews } from "../lib/ipc/windowsClient";
import { externalList } from "../lib/ipc/externalFilesClient";
import { listWorkspaces } from "../lib/ipc/workspaceClient";
import { commentsMovedBetween, commentsMovedElsewhere, readComments } from "./store/commentSaves";
import { followMove, followMoveBetween } from "./store/moves";
import { asOwnWork, asOwnWorkAt } from "./store/ownWork";
import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./store/types";
import { useUiStore } from "./store/uiStore";
import type { FilePlace } from "./workspace/moveBetween";
import type { Workspace } from "./workspace/types";

/** Takes in what another window did to something this one may show too. */
export async function takeInNews(news: WindowNews, set: WorkspaceStoreSet, get: WorkspaceStoreGet): Promise<void> {
  switch (news.kind) {
    case "folders": {
      const list = await listWorkspaces();
      // Which of them this window shows is its own to say.
      const { activeWorkspaceId, folderIds } = get();
      return get().hydrateWorkspaces({ ...list, activeWorkspaceId, shownWorkspaceIds: folderIds });
    }
    case "outsideFiles":
      return get().outsideFilesChanged(await externalList());
    case "comments":
      return readComments(set, get, news.workspaceId);
    case "conversations":
      // Those of a folder not shown here yet are read when it is.
      if (get().conversations[news.workspaceId]) await get().loadConversations(news.workspaceId);
      return;
    case "moving":
      return moveBegan(set, get, news.from, news.to);
    case "moved":
      return moveEnded(news.from, news.to, news.isDone);
    case "showConversation":
      if (get().chatWorkspace()?.id !== news.workspaceId) get().showChatOf(news.workspaceId);
      return useUiStore.getState().openChat();
  }
}

/** The moves under way in other windows, by where they go from and to. */
const underWay = new Map<string, (isDone: boolean) => void>();
const keyOf = (from: string, to: string) => `${from}\n${to}`;

/** Until it ends, what the folder watch says of these paths waits, as it does
 *  for a move of this window's own. */
function moveBegan(set: WorkspaceStoreSet, get: WorkspaceStoreGet, from: string, to: string): void {
  const ended = new Promise<boolean>((end) => underWay.set(keyOf(from, to), end));
  const folders = get().workspaces.filter((item) => item.kind === "real");
  const within = folders.flatMap(({ id, path }) => {
    const here = { from: pathWithin(path, from), to: pathWithin(path, to) };
    return here.from === null || here.to === null ? [] : [{ id, from: here.from, to: here.to }];
  });
  for (const { id, from: old, to: next } of within) {
    void asOwnWork(id, [old, next], async () => {
      if (!(await ended)) return;
      const now = Date.now();
      commentsMovedElsewhere(get, id, old, next, now);
      followMove(set, get, id, old, next, now);
    });
  }
  const [left, came] = [placeOf(folders, from), placeOf(folders, to)];
  if (within.length > 0 || !left || !came) return;
  void asOwnWorkAt([left, came], async () => {
    if (!(await ended)) return;
    const move = { from: left, to: came, timestamp: Date.now() };
    commentsMovedBetween(move);
    followMoveBetween(set, get, move);
  });
}

/** Where a file is in the user's folders: one may be inside another, and then it
 *  is in the inner one. */
function placeOf(folders: readonly Workspace[], file: string): FilePlace | null {
  const places = folders.flatMap(({ id, path }) => {
    const inside = pathWithin(path, file);
    return inside === null ? [] : [{ workspaceId: id, path: inside }];
  });
  return places.sort((one, other) => one.path.length - other.path.length)[0] ?? null;
}

function moveEnded(from: string, to: string, isDone: boolean): void {
  underWay.get(keyOf(from, to))?.(isDone);
  underWay.delete(keyOf(from, to));
}

/** The path from `folder` on, or null when it is not in there. */
function pathWithin(folder: string, path: string): string | null {
  const start = folder.endsWith("/") ? folder : `${folder}/`;
  return path.startsWith(start) ? path.slice(start.length) : null;
}
