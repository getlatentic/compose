import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast, showToast } from "../../features/toast/toastStore";
import {
  externalAdd,
  externalRemove,
} from "../../lib/ipc/externalFilesClient";
import { LOOSE_WORKSPACE_ID } from "../workspace/workspaces";
import { applyExternalFiles, looseEntries } from "../workspace/files";
import { closeWorkspaceFileTab, openWorkspaceFile, reorderOpenTabs } from "../workspace/tabs";
import type { Workspace } from "../workspace/types";
import { flushActiveEditor } from "../../lib/editor/editorFlush";
import { updateWorkspace } from "./internals";
import { keepBeside } from "./unsavedCopies";
import { loadBufferIfMissing } from "./bufferLoader";
import { settleLooseFocus } from "./looseFocus";
import { selectLooseWorkspace } from "./activeWorkspace";
import { persistTabs } from "./persistence";
import { pruneNavHistory, pushNavEntry } from "./navigation";

/**
 * External files: documents opened from outside any workspace, edited
 * at their real absolute path. They live in the loose pseudo-workspace —
 * present in `workspaces[]` so buffers/tabs/save reuse the workspace
 * machinery, but never the ACTIVE workspace: `focusedArea` says whether the
 * editor is showing it, while the sidebar tree/chat/switcher stay on the real
 * workspace throughout.
 */

function looseWorkspaceOf(get: WorkspaceStoreGet): Workspace | null {
  return selectLooseWorkspace(get());
}

/** Puts what is still unsaved of an external file in a new file beside it, as
 *  its buffer is about to go. False when that failed. */
async function keepUnsavedBeside(get: WorkspaceStoreGet, path: string): Promise<boolean> {
  const unsaved = () => {
    flushActiveEditor();
    const buffer = looseWorkspaceOf(get)?.fileContents[path];
    return buffer?.dirty || buffer?.conflict ? buffer : null;
  };
  let kept: string | null = null;
  // Again when more was typed while a copy was made.
  for (let left = unsaved(); left && left.content !== kept; left = unsaved()) {
    try {
      await keepBeside(path, left);
    } catch {
      showErrorToast("Your unsaved changes could not be kept in a copy. To remove the file anyway, close its tab first.");
      return false;
    }
    kept = left.content;
  }
  if (kept === null) {
    return true;
  }
  looseWorkspaceOf(get)?.fileContents[path]?.note?.discard();
  showToast({ kind: "info", message: "Your unsaved changes are in a new file beside the original." });
  return true;
}

export const createLooseFilesSlice = (
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
): Pick<
  WorkspaceState,
  | "focusedArea"
  | "focusedWorkspace"
  | "openLooseFile"
  | "selectLooseFile"
  | "closeLooseTab"
  | "reorderLooseTab"
  | "removeLooseFile"
  | "hydrateExternalFiles"
  | "outsideFilesChanged"
> => ({
  focusedArea: "workspace",
  focusedWorkspace: () => {
    const state = get();
    return state.focusedArea === "loose" ? looseWorkspaceOf(get) : state.activeWorkspace();
  },
  hydrateExternalFiles: (list) => {
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, LOOSE_WORKSPACE_ID, (item) =>
        applyExternalFiles(item, list),
      ),
    }));
  },
  outsideFilesChanged: (list) => {
    const listed = new Set(list.files.map((file) => file.path));
    const goneTabs = (looseWorkspaceOf(get)?.openFilePaths ?? []).filter((path) => !listed.has(path));
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, LOOSE_WORKSPACE_ID, (item) => ({
        ...goneTabs.reduce(closeWorkspaceFileTab, item),
        files: looseEntries(list.files),
      })),
      ...pruneNavHistory(state, (entry) => entry.workspaceId !== LOOSE_WORKSPACE_ID || entry.kind !== "file" || listed.has(entry.id)),
    }));
    settleLooseFocus(set, get);
  },
  openLooseFile: async (absolutePath: string) => {
    let added;
    try {
      added = await externalAdd(absolutePath);
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not open file");
      return;
    }
    // The registry canonicalizes (symlinks, `/tmp` → `/private/tmp`), so key
    // everything on ITS spelling of the path, not the OS event's. UNION with
    // the entries already in the store: multi-file opens run concurrently and
    // their add-responses can land out of order, so a stale (shorter) list
    // must never drop a row a sibling call just added.
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, LOOSE_WORKSPACE_ID, (item) => {
        const known = new Set(item.files.map((entry) => entry.relativePath));
        const fresh = looseEntries(added.list.files).filter(
          (entry) => !known.has(entry.relativePath),
        );
        return fresh.length === 0 ? item : { ...item, files: [...item.files, ...fresh] };
      }),
    }));
    await get().selectLooseFile(added.path);
  },
  selectLooseFile: async (absolutePath: string) => {
    const loose = looseWorkspaceOf(get);
    if (!loose || !loose.files.some((entry) => entry.relativePath === absolutePath)) {
      return;
    }
    set((state) => {
      const updated = updateWorkspace(state.workspaces, LOOSE_WORKSPACE_ID, (item) =>
        openWorkspaceFile(item, absolutePath),
      );
      const navPatch = pushNavEntry(state, {
        kind: "file",
        id: absolutePath,
        workspaceId: LOOSE_WORKSPACE_ID,
      });
      return {
        workspaces: updated,
        focusedArea: "loose" as const,
        ...(navPatch ?? {}),
      };
    });
    persistTabs(get().workspaces, LOOSE_WORKSPACE_ID);

    await loadBufferIfMissing(set, get, LOOSE_WORKSPACE_ID, absolutePath);
  },
  closeLooseTab: (absolutePath: string) => {
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, LOOSE_WORKSPACE_ID, (item) =>
        closeWorkspaceFileTab(item, absolutePath),
      ),
    }));
    settleLooseFocus(set, get);
    persistTabs(get().workspaces, LOOSE_WORKSPACE_ID);
  },
  reorderLooseTab: (fromPath: string, toPath: string) => {
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, LOOSE_WORKSPACE_ID, (item) => ({
        ...item,
        openFilePaths: reorderOpenTabs(item.openFilePaths, fromPath, toPath),
      })),
    }));
    persistTabs(get().workspaces, LOOSE_WORKSPACE_ID);
  },
  removeLooseFile: async (absolutePath: string) => {
    // Removing = stop tracking. The file gets what was typed in it, as it would
    // by itself. Where the user was asked which text to keep, theirs goes in a
    // copy: this row's ✕ promises to leave the newer file alone.
    flushActiveEditor();
    const note = looseWorkspaceOf(get)?.fileContents[absolutePath]?.note;
    if (note && !note.state.isAsking) {
      // One that finds the file changed asks first.
      const state = await note.save().catch(() => note.state);
      if (state.isAsking) {
        showErrorToast("This file changed on disk. Choose which text to keep, or remove it again.");
        return;
      }
    }

    if (!(await keepUnsavedBeside(get, absolutePath))) {
      return;
    }
    // Its tab goes now, so nothing more can be typed in it.
    get().closeLooseTab(absolutePath);

    let registered;
    try {
      registered = await externalRemove(absolutePath);
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not remove file");
      return;
    }
    // It may have been opened again meanwhile, and typed in.
    const kept = await keepUnsavedBeside(get, absolutePath);
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, LOOSE_WORKSPACE_ID, (item) => ({
        ...(kept ? closeWorkspaceFileTab(item, absolutePath) : item),
        files: looseEntries(registered.files),
      })),
      // Back/Forward must not resurrect the removed file — a loose nav
      // entry re-adds on apply, which would undo the removal.
      ...pruneNavHistory(
        state,
        (entry) =>
          !(
            entry.kind === "file" &&
            entry.workspaceId === LOOSE_WORKSPACE_ID &&
            entry.id === absolutePath
          ),
      ),
    }));
    settleLooseFocus(set, get);
    persistTabs(get().workspaces, LOOSE_WORKSPACE_ID);
  },
});
