import { useEffect } from "react";
import { subscribeToWorkspaceFs } from "../lib/ipc/fileWatcherClient";
import { lookAtNoteFiles } from "../lib/ipc/liveNotesClient";
import { leaveChatNotShown } from "./store/conversationsHelpers";
import { useWorkspaceStore } from "./workspaceStore";

/** Reads each folder the window shows, and follows what changes in it on disk. */
export function useShownFolders(): void {
  const folderIds = useWorkspaceStore((state) => state.folderIds);

  useEffect(() => {
    followShownFolders(folderIds);
  }, [folderIds]);
  useEffect(() => () => followShownFolders([]), []);

  // What a watcher gap missed while the app was in the background is read as
  // the user comes back. The store keeps repeats apart.
  useEffect(() => {
    if (folderIds.length === 0) return;
    function onFocus() {
      const { refreshWorkspaceTree } = useWorkspaceStore.getState();
      for (const id of folderIds) void refreshWorkspaceTree(id);
      // A file outside every workspace may have had its watch miss something too.
      void lookAtNoteFiles().catch(() => undefined);
    }
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [folderIds]);
}

/** How to stop following each folder followed now. */
const followed = new Map<string, () => void>();

/** Follows these folders. One that stays is neither read nor subscribed to again. */
function followShownFolders(folderIds: readonly string[]): void {
  for (const [id, stop] of [...followed]) {
    if (folderIds.includes(id)) continue;
    followed.delete(id);
    stop();
  }
  for (const id of folderIds) {
    if (!followed.has(id)) followed.set(id, follow(id));
  }
}

function follow(folderId: string): () => void {
  const store = useWorkspaceStore.getState();
  void store.loadWorkspaceFiles(folderId);
  // Best-effort: the refresh on focus reads what these events would have told.
  const subscribed = subscribeToWorkspaceFs(folderId, (event) => void store.handleFsEvent(folderId, event)).catch(
    () => () => undefined,
  );
  return () => {
    void subscribed.then((unsubscribe) => unsubscribe());
    leaveChatNotShown(useWorkspaceStore.getState, folderId);
  };
}
