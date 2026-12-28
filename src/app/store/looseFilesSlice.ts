import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast } from "../../features/toast/toastStore";
import {
  externalAdd,
  externalRemove,
} from "../../lib/ipc/externalFilesClient";
import { LOOSE_WORKSPACE_ID } from "../workspace/workspaces";
import { applyExternalFiles, looseEntries } from "../workspace/files";
import { closeWorkspaceFileTab, openWorkspaceFile, reorderOpenTabs } from "../workspace/tabs";
import type { Workspace } from "../workspace/types";
import { flushActiveEditor } from "../../lib/editor/editorFlush";
import { saveBuffer } from "./saveBuffer";
import { loadBufferIfMissing } from "./bufferLoader";
import { commitOutgoingFile, settleLooseFocus } from "./editorHandoff";
import { selectLooseWorkspace } from "./activeWorkspace";
import { updateWorkspace } from "./internals";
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
    // must never drop a row a sibling call just added — losing the row also
    // silently stops that file's autosave (the implicit-save guard checks it).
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
    commitOutgoingFile(get, { id: LOOSE_WORKSPACE_ID, path: absolutePath });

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
    // Removing = stop tracking; the file on disk is untouched. Persist this
    // file's pending edits first (best-effort) so nothing typed is lost with
    // the tab — just this one buffer, not an app-wide flush. A CONFLICTED
    // buffer is skipped like the quit-flush skips it: writing it would
    // force-overwrite the newer on-disk version this row's ✕ promises to
    // leave alone.
    flushActiveEditor();
    const loose = looseWorkspaceOf(get);
    const buffer = loose?.fileContents[absolutePath];
    if (loose && buffer?.dirty && !buffer.conflict) {
      // A failed write does not keep the file: the user asked to stop tracking
      // it. One that found the file changed does, as its text is only here.
      await saveBuffer(set, get, LOOSE_WORKSPACE_ID, absolutePath).catch(() => undefined);
      if (looseWorkspaceOf(get)?.fileContents[absolutePath]?.conflict) {
        showErrorToast("This file changed on disk. Choose which text to keep, or remove it again.");
        return;
      }
    }

    let registered;
    try {
      registered = await externalRemove(absolutePath);
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : "Could not remove file");
      return;
    }
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, LOOSE_WORKSPACE_ID, (item) => {
        const withoutTab = closeWorkspaceFileTab(item, absolutePath);
        return { ...withoutTab, files: looseEntries(registered.files) };
      }),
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
