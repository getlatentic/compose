/**
 * The launch screen's data, handed over by the native side before this bundle
 * ran — see `src-tauri/src/boot_payload.rs`. The workspace list, the active
 * vault's file tree and the open document are injected as a page global before
 * the document is parsed, so the store below is *seeded* with them and the
 * first render is the finished app rather than an empty shell that fills in a
 * pane at a time.
 *
 * The payload is an optimisation, never a source of truth: it is absent in the
 * browser preview, on a first launch with nothing on disk, and whenever the
 * native read missed its deadline. The IPC fan-out that used to be the only
 * path still runs and still has the last word.
 */

import type { ExternalFilesList } from "../../lib/ipc/externalFilesClient";
import type { WorkspaceFileEntry } from "../../lib/ipc/filesClient";
import type { WorkspaceListResult } from "../../lib/ipc/workspaceClient";
import { applyExternalFiles, applyFileSnapshot, applyPaintedFile } from "../workspace/files";
import { createLooseWorkspace, hydrateWorkspaceRecords } from "../workspace/workspaces";
import type { Workspace } from "../workspace/types";
import type { WorkspaceState } from "./types";
import { showingFolders, type WindowFolders } from "./windowFolders";

interface BootActiveFile {
  content: string;
  lastModifiedMs: number;
  relativePath: string;
  workspaceId: string;
}

export interface BootPayload {
  activeFile: BootActiveFile | null;
  externalFiles: ExternalFilesList | null;
  trees: BootTree[];
  workspaces: WorkspaceListResult;
}

/** What the last scan of a shown folder found. */
interface BootTree {
  workspaceId: string;
  files: WorkspaceFileEntry[];
  folders: string[];
}

function readGlobal(): BootPayload | null {
  if (typeof window === "undefined") {
    return null;
  }
  const raw = (window as { __COMPOSE_BOOT__?: unknown }).__COMPOSE_BOOT__;
  if (!raw || typeof raw !== "object") {
    return null;
  }
  const payload = raw as Partial<BootPayload>;
  // The workspace list is the one field the seed can't be built without.
  if (!payload.workspaces || !Array.isArray(payload.workspaces.workspaces)) {
    return null;
  }
  return {
    activeFile: payload.activeFile ?? null,
    externalFiles: payload.externalFiles ?? null,
    trees: Array.isArray(payload.trees) ? payload.trees : [],
    workspaces: payload.workspaces,
  };
}

const BOOT_PAYLOAD = readGlobal();

/** The payload this launch was given, or null when there wasn't one. */
export function bootPayload(): BootPayload | null {
  return BOOT_PAYLOAD;
}

/**
 * Initial workspace-store state built from the payload — spread over the
 * slices' own defaults at store creation, so it is in place before the first
 * render rather than applied by an effect after one.
 */
export function bootSeed(): Partial<WorkspaceState> {
  const payload = BOOT_PAYLOAD;
  if (!payload) {
    return {};
  }
  const { activeWorkspaceId, shownWorkspaceIds, onboarding, workspaces: records } = payload.workspaces;
  const real = hydrateWorkspaceRecords([], records).map((workspace) => seedWorkspace(workspace, payload));
  const loose = payload.externalFiles
    ? applyExternalFiles(createLooseWorkspace(), payload.externalFiles)
    : createLooseWorkspace();
  return {
    ...showingFolders(NO_FOLDERS, shownWorkspaceIds, activeWorkspaceId),
    onboarding,
    workspaces: [...real, loose],
  };
}

const NO_FOLDERS: WindowFolders = { folderIds: [], activeWorkspaceId: null, chatFolderId: null, newNoteDir: "" };

/** The tree and the open document, on the workspace that will be showing them.
 *  Its text is painted only when it is still the file the tabs point at — a
 *  payload can only ever be as fresh as the moment it was read. */
function seedWorkspace(workspace: Workspace, payload: BootPayload): Workspace {
  const tree = payload.trees.find((item) => item.workspaceId === workspace.id);
  if (!tree) {
    return workspace;
  }
  // Folders as well as files: a folder with no markdown file in it is invisible
  // to the file list, and those rows arriving late are a visible reflow.
  const seeded = applyFileSnapshot(
    tree.folders.length > 0 ? { ...workspace, folders: tree.folders } : workspace,
    tree.files,
  );
  const active = payload.activeFile;
  if (!active || active.workspaceId !== seeded.id || active.relativePath !== seeded.activeFilePath) {
    return seeded;
  }
  return applyPaintedFile(seeded, active.relativePath, active.content);
}
