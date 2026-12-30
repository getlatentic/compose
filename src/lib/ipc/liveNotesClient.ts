import { invoke } from "@tauri-apps/api/core";

import { isTauriRuntime } from "../runtime/desktopRuntime";
import { openPreviewNote } from "../workspace/previewNotes";
import { invokeFile } from "./filesClient";
import type { TextFile } from "./textEncodingClient";

/**
 * The one live copy of each open note. The app keeps it, saves it and watches
 * its file; every window that shows the note types in it. The browser preview
 * has one window and keeps its own (`previewNotes.ts`).
 */

export interface NoteUpdate {
  /** The view it was typed in, or null when no view has it already. */
  by: number | null;
  /** A CodeMirror `ChangeSet` as JSON. */
  edits: unknown;
  /** The front matter from now on, when it changed. */
  head?: string;
}

export interface NoteSnapshot {
  version: number;
  head: string;
  body: string;
}

export type PushedEdits =
  | { kind: "taken"; version: number }
  | { kind: "behind"; updates: NoteUpdate[] }
  | { kind: "tooFarBehind"; snapshot: NoteSnapshot; taken: number };

/** Edits every view is told of. The first was made to version `from`. */
export interface NoteNews {
  from: number;
  updates: NoteUpdate[];
}

/** How a note stands with its file. */
export interface NoteState {
  /** It has text the file does not. */
  isUnsaved: boolean;
  /** Another program changed the same lines, and the user is to choose. */
  isAsking: boolean;
  /** The file was deleted. Only the user brings it back. */
  isGone: boolean;
  /** Why the last save failed. */
  error: string | null;
}

/** Which text stays when another program changed the same lines. */
export type KeptText = "mine" | "theirs";

/** One view of a note's live copy. */
export interface LiveNote {
  readonly view: number;
  readonly start: NoteSnapshot;
  readonly state: NoteState;
  push(version: number, edits: unknown[]): Promise<PushedEdits>;
  since(version: number): Promise<PushedEdits>;
  /** Tells of what happens to the note, from its opening on. The latest listener
   *  takes the place of the one before. */
  listen(onNews: (news: NoteNews) => void, onState: (state: NoteState) => void): () => void;
  /** Sets the front matter, which the editor does not show. */
  setHead(head: string): Promise<void>;
  /** Saves it now. A deleted file comes back only with `bringBack`. */
  save(options: { bringBack: boolean }): Promise<NoteState>;
  resolve(keep: KeptText): Promise<NoteState>;
  close(): Promise<void>;
  /** Closes it without what is unsaved. */
  discard(): Promise<void>;
}

/** Matches `LIVE_NOTE_EVENT` in `src-tauri/src/live_notes/mod.rs`. */
const LIVE_NOTE_EVENT = "live-note";

type NoteEvent = { note: number } & ({ kind: "edited"; news: NoteNews } | { kind: "state"; state: NoteState });
type Hear = (event: NoteEvent) => void;

/** A note may have several views in one window. */
const listeners = new Map<number, Set<Hear>>();
/** What was told while a note is being opened: it may be of that note, whose
 *  number this page does not know yet. */
const early: NoteEvent[] = [];
let opening = 0;
let begun: Promise<void> | null = null;

/** This page shows no note yet, whatever the one before it in the window did. */
async function begin(): Promise<void> {
  const { getCurrentWebviewWindow } = await import("@tauri-apps/api/webviewWindow");
  await getCurrentWebviewWindow().listen<NoteEvent>(LIVE_NOTE_EVENT, ({ payload }) => {
    if (opening > 0) early.push(payload);
    for (const hear of listeners.get(payload.note) ?? []) hear(payload);
  });
  await invoke("live_notes_begin");
}

function listenTo(note: number, hear: Hear): () => void {
  const hearing = listeners.get(note) ?? new Set();
  listeners.set(note, hearing.add(hear));
  return () => {
    hearing.delete(hear);
    if (hearing.size === 0 && listeners.get(note) === hearing) listeners.delete(note);
  };
}

/** Opens a view of the note's live copy. Rejects as reading its file would. */
export async function openLiveNote(file: TextFile): Promise<LiveNote> {
  if (!isTauriRuntime()) {
    if (file.kind === "external") throw new Error("The preview has no files outside its workspace");
    return openPreviewNote(file.workspaceId, file.relativePath);
  }
  begun ??= begin().catch((error: unknown) => {
    begun = null;
    throw error;
  });
  await begun;
  opening++;
  try {
    const opened = await invokeFile<{ note: number; view: number; snapshot: NoteSnapshot; state: NoteState }>("live_note_open", { file });
    return liveNote(opened);
  } finally {
    opening--;
    if (opening === 0) early.length = 0;
  }
}

function liveNote({ note, view, snapshot, state }: { note: number; view: number; snapshot: NoteSnapshot; state: NoteState }): LiveNote {
  // Held until someone listens.
  const waiting = early.filter((event) => event.note === note);
  let stop = listenTo(note, (event) => waiting.push(event));
  return {
    view,
    start: snapshot,
    state,
    push: (version, edits) => invokeFile("live_note_push", { note, view, version, edits }),
    since: (version) => invokeFile("live_note_since", { note, view, version }),
    listen(onNews, onState) {
      stop();
      const hear: Hear = (event) => (event.kind === "edited" ? onNews(event.news) : onState(event.state));
      stop = listenTo(note, hear);
      waiting.splice(0).forEach(hear);
      return stop;
    },
    setHead: (head) => invokeFile("live_note_set_head", { note, head }),
    save: ({ bringBack }) => invokeFile("live_note_save", { note, bringBack }),
    resolve: (keep) => invokeFile("live_note_resolve", { note, keep }),
    async close() {
      stop();
      await invokeFile("live_note_close", { note, view });
    },
    async discard() {
      stop();
      await invokeFile("live_note_discard", { note, view });
    },
  };
}

/** Saves every open note, before something reads the files. Gives how many
 *  could not be saved. */
export async function saveLiveNotes(): Promise<number> {
  return isTauriRuntime() ? invoke<number>("live_notes_save_all") : 0;
}

/** The window came to the front: files outside a workspace are not watched. */
export async function lookAtNoteFiles(): Promise<void> {
  if (isTauriRuntime()) await invoke("live_notes_look_at_files");
}
