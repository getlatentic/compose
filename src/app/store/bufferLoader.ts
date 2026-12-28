import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast } from "../../features/toast/toastStore";
import { flushActiveEditor } from "../../lib/editor/editorFlush";
import { FileNotFoundError, FileNotUtf8Error, FileTooLargeError } from "../../lib/ipc/filesClient";
import { applyNote } from "../workspace/files";
import { closeWorkspaceFileTab } from "../workspace/tabs";
import type { Workspace } from "../workspace/types";
import { settleLooseFocus } from "./looseFocus";
import { carryTyping, openNote } from "./openNotes";
import { errorMessage, largeFileKey, updateWorkspace } from "./internals";
import { persistTabs } from "./persistence";

/** Files whose note is being opened, keyed `${workspaceId}\n${path}`. Another
 *  caller gets the end of the same opening: a save must not end before what was
 *  typed meanwhile is in the note. */
const loadingBuffers = new Map<string, Promise<void>>();

function without(files: Record<string, number>, key: string): Record<string, number> {
  const { [key]: _removed, ...rest } = files;
  return rest;
}

/** The single buffer loader: open a file's note if it isn't open yet, and put
 *  its text in the buffer. `selectFile` uses it on a tab click; an editor effect uses it for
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
  if (!workspace || workspace.fileContents[path]?.note) {
    return;
  }
  const key = largeFileKey(workspaceId, path);
  if (get().largeFiles[key] !== undefined) {
    return;
  }
  let loading = loadingBuffers.get(key);
  if (!loading) {
    loading = loadBuffer(set, get, workspace, path).finally(() => loadingBuffers.delete(key));
    loadingBuffers.set(key, loading);
  }
  await loading;
}

async function loadBuffer(set: WorkspaceStoreSet, get: WorkspaceStoreGet, workspace: Workspace, path: string): Promise<void> {
  const workspaceId = workspace.id;
  const key = largeFileKey(workspaceId, path);
  try {
    const note = await openNote(set, get, workspace, path);
    // What was typed in the text a launch painted may still be in the editor.
    flushActiveEditor();
    const opened = get().workspaces.find((item) => item.id === workspaceId);
    if (!opened || !(opened.openFilePaths.includes(path) || opened.activeFilePath === path) || opened.fileContents[path]?.note) {
      // Its tab closed, or its file got another name, meanwhile.
      await note.close();
      return;
    }
    const painted = opened.fileContents[path];
    if (painted) carryTyping(note, path, painted);
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspaceId, (item) => applyNote(item, path, note)),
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
    const hasTyping = current?.fileContents[path]?.dirty ?? false;
    if (hasTyping) {
      showErrorToast(gone ? `${path} is no longer there.` : errorMessage(error, "Could not open file"));
      return;
    }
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
    showErrorToast(errorMessage(error, "Could not open file"));
  }
}
