import { parseFrontmatter } from "@latentic/live-markdown";

import { showErrorToast } from "../../features/toast/toastStore";
import { isPlainTextPath } from "../../lib/documents/documentKind";
import { OpenNote, type NoteChange } from "../../lib/documents/openNote";
import { flushActiveEditor } from "../../lib/editor/editorFlush";
import { editorText } from "../../lib/editor/editorText";
import { openLiveNote } from "../../lib/ipc/liveNotesClient";
import type { TextFile } from "../../lib/ipc/textEncodingClient";
import { applyNote } from "../workspace/files";
import type { Workspace, WorkspaceFileBuffer } from "../workspace/types";
import { errorMessage } from "./internals";
import type { WorkspaceState, WorkspaceStoreGet, WorkspaceStoreSet } from "./types";

/**
 * The notes open in this window. Each is held by its buffer in the store, so
 * it goes where the buffer goes when its file is renamed, and is closed when no
 * buffer holds it. The buffer's text follows the note: nothing here writes it.
 */

const fileOf = (workspace: Workspace, path: string): TextFile =>
  workspace.kind === "loose"
    ? { kind: "external", path }
    : { kind: "workspace", workspaceId: workspace.id, relativePath: path };

const notesIn = (workspaces: Workspace[]): OpenNote[] =>
  workspaces.flatMap(({ fileContents }) => Object.values(fileContents).flatMap(({ note }) => note ?? []));

/** Opens the live copy of a file. Rejects as reading the file would. */
export async function openNote(set: WorkspaceStoreSet, get: WorkspaceStoreGet, workspace: Workspace, path: string): Promise<OpenNote> {
  const live = await openLiveNote(fileOf(workspace, path));
  return new OpenNote(
    live,
    (note, change) => noteChanged(set, get, note, change),
    (error) => showErrorToast(errorMessage(error, "What you typed could not be saved. Compose tries again as you type.")),
  );
}

function noteChanged(set: WorkspaceStoreSet, get: WorkspaceStoreGet, note: OpenNote, { before, isFromOutside }: NoteChange): void {
  const place = get().workspaces.flatMap((workspace) => {
    const path = Object.keys(workspace.fileContents).find((name) => workspace.fileContents[name].note === note);
    return path === undefined ? [] : [{ id: workspace.id, path }];
  })[0];
  if (!place) return;
  set((state) => {
    const workspaces = state.workspaces.map((item) => (item.id === place.id ? applyNote(item, place.path, note) : item));
    return workspaces.every((item, index) => item === state.workspaces[index]) ? state : { workspaces };
  });
  const { isUnsaved, error } = note.state;
  if (error !== null && error !== before.error) showErrorToast(`${place.path} could not be saved: ${error}`);
  // The search index reads the files.
  if (isFromOutside || (before.isUnsaved && !isUnsaved)) void get().rebuildWorkspaceIndex(place.id);
}

/** Closes the notes the store let go of. */
export function closeNotesLetGo({ workspaces }: WorkspaceState, before: WorkspaceState): void {
  if (workspaces === before.workspaces) return;
  const kept = new Set(notesIn(workspaces));
  const gone = notesIn(before.workspaces).filter((note) => !kept.has(note));
  if (gone.length === 0) return;
  // One of them may still be on screen, with text in a table cell.
  flushActiveEditor();
  for (const note of gone) void closeNote(note);
}

async function closeNote(note: OpenNote): Promise<void> {
  try {
    const error = await note.close();
    if (error !== null) showErrorToast(`A note you closed could not be saved: ${error}`);
  } catch (error) {
    showErrorToast(errorMessage(error, "A note you closed could not be saved."));
  }
}

/** Puts what is typed so far of the note on screen in its buffer. */
export function refreshShownNote(get: WorkspaceStoreGet): void {
  const shown = get().focusedWorkspace();
  shown?.fileContents[shown.activeFilePath]?.note?.refresh();
}

/** Once the app has all that is typed in this window. */
export async function settleNotes(get: WorkspaceStoreGet): Promise<void> {
  flushActiveEditor();
  await Promise.all(notesIn(get().workspaces).map((note) => note.document.settle()));
}

const isAt = (path: string, place: string) => path === place || path.startsWith(`${place}/`);

/** Saves the open notes at `place`, a note or a folder. Gives the paths of those
 *  whose text is still nowhere else. */
export async function unsavedNotesIn(get: WorkspaceStoreGet, workspaceId: string, place: string): Promise<Set<string>> {
  flushActiveEditor();
  const workspace = get().workspaces.find((item) => item.id === workspaceId);
  const open = Object.entries(workspace?.fileContents ?? {}).filter(([path]) => isAt(path, place));
  const unsaved = await Promise.all(
    open.map(async ([path, { dirty, note }]) => {
      const state = await note?.save().catch(() => note.state);
      return (state ? state.isUnsaved || state.isAsking : dirty) ? [path] : [];
    }),
  );
  return new Set(unsaved.flat());
}

/** Saves the open notes at `place` before their files are deleted, so the copy
 *  in the trash has the user's latest work. Where the user was asked which text
 *  to keep, that is theirs: the other goes in the note's history. */
export async function saveNotesIn(get: WorkspaceStoreGet, workspaceId: string, place: string): Promise<void> {
  const unsaved = await unsavedNotesIn(get, workspaceId, place);
  const workspace = get().workspaces.find((item) => item.id === workspaceId);
  const asked = [...unsaved].flatMap((path) => workspace?.fileContents[path]?.note ?? []);
  // Best effort: the user asked for the deletion.
  await Promise.all(asked.map((note) => note.resolve("mine").catch(() => undefined)));
}

/** Gives the note what was typed in the text a launch painted, before the note
 *  was there. */
export function carryTyping(note: OpenNote, path: string, { painted, content }: WorkspaceFileBuffer): void {
  if (painted === undefined || painted === content) return;
  // Plain text has no front matter, whatever it looks like: only the mark some
  // programs put at the start of a file is not in the text.
  const isPlain = isPlainTextPath(path);
  const body = (text: string) => editorText(isPlain ? text.replace(/^\uFEFF/, "") : parseFrontmatter(text).body);
  note.takeTyping(body(painted), body(content));
}
