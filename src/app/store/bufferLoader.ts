import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast } from "../../features/toast/toastStore";
import { FileNotFoundError, FileNotUtf8Error, FileTooLargeError } from "../../lib/ipc/filesClient";
import { applyFileBuffer } from "../workspace/files";
import { closeWorkspaceFileTab } from "../workspace/tabs";
import { readFileFor } from "./bufferIo";
import { settleLooseFocus } from "./editorHandoff";
import { largeFileKey, updateWorkspace } from "./internals";
import { persistTabs } from "./persistence";

/** Files whose buffer is being read, keyed `${workspaceId}\n${path}`, so the
 *  editor's load-if-missing effect never races `selectFile` into a duplicate
 *  read of the same file. */
const loadingBuffers = new Set<string>();

function without(files: Record<string, number>, key: string): Record<string, number> {
  const { [key]: _removed, ...rest } = files;
  return rest;
}

/** The single buffer loader: read a file's content into its buffer if it isn't
 *  loaded yet. `selectFile` uses it on a tab click; an editor effect uses it for
 *  every other path that points `activeFilePath` at an unread file — closing or
 *  deleting a tab, restoring tabs on open — which used to strand the editor on
 *  "Loading file…" because only `selectFile` ever read. */
export async function loadBufferIfMissing(
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
  workspaceId: string,
  path: string,
): Promise<void> {
  if (!path) {
    return;
  }
  const workspace = get().workspaces.find((item) => item.id === workspaceId);
  if (!workspace || workspace.fileContents[path]) {
    return;
  }
  const key = largeFileKey(workspaceId, path);
  if (get().largeFiles[key] !== undefined) {
    return;
  }
  if (loadingBuffers.has(key)) {
    return;
  }
  loadingBuffers.add(key);
  try {
    const buffer = await readFileFor(workspace, path);
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspaceId, (item) =>
        applyFileBuffer(item, path, buffer),
      ),
      notUtf8Files: without(state.notUtf8Files, key),
    }));
  } catch (error) {
    // Not a failure: the file is shown a window at a time, and its tab stays.
    if (error instanceof FileTooLargeError) {
      const sizeBytes = error.sizeBytes;
      set((state) => ({ largeFiles: { ...state.largeFiles, [key]: sizeBytes } }));
      return;
    }
    // The tab stays and says why it shows no text. Nothing is remembered that
    // stops the next read: the file may have been saved as UTF-8 since.
    if (error instanceof FileNotUtf8Error) {
      set((state) => ({ notUtf8Files: { ...state.notUtf8Files, [key]: (state.notUtf8Files[key] ?? 0) + 1 } }));
      return;
    }
    // A tab whose file is GONE (deleted externally, stale restored tab) must
    // not strand on a forever-blank editor: when the file list agrees the file
    // no longer exists — or the read itself says NotFound, which is
    // authoritative — close the tab; otherwise (transient read hiccup) keep it
    // and surface the error. The workspace list is only trustworthy
    // once its scan has SETTLED: an OS-open racing the boot scan of a large
    // vault must not get its tab silently closed by a still-empty list. The
    // loose list is the registry itself, current by construction.
    const current = get().workspaces.find((item) => item.id === workspaceId);
    const stillListed = current?.files.some((entry) => entry.relativePath === path) ?? false;
    const listSettled = current?.kind === "loose" || current?.scanState === "ready";
    // A read that answers NotFound is authoritative about the file whatever the
    // list says: the loose list is the registry of files the user OPENED, which
    // outlives the file on disk, so an entry there must not strand its tab on a
    // blank editor.
    const gone = error instanceof FileNotFoundError;
    if (gone || (!stillListed && listSettled)) {
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspaceId, (item) =>
          closeWorkspaceFileTab(item, path),
        ),
      }));
      settleLooseFocus(set, get);
      persistTabs(get().workspaces, workspaceId);
      // Closing a tab the list still offers needs saying; when the list already
      // agrees the file is gone, the tab closing is the expected end of it.
      if (gone && stillListed) {
        showErrorToast(`${path} is no longer there.`);
      }
      return;
    }
    showErrorToast(error instanceof Error ? error.message : "Could not open file");
  } finally {
    loadingBuffers.delete(key);
  }
}
