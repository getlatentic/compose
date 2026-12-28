import { ChangeSet, Text } from "@codemirror/state";
import { parseFrontmatter } from "@latentic/live-markdown";

import type { KeptText, LiveNote, NoteNews, NoteState, PushedEdits } from "../lib/ipc/liveNotesClient";
import { FileNotFoundError } from "../lib/workspace/fileErrors";
import { isPlainTextPath } from "../lib/documents/documentKind";
import type { TextFile } from "../lib/ipc/textEncodingClient";

/**
 * The app's side of the notes, for tests of the page: files in memory, and a
 * live copy of each open one. A test says when the app saves by itself
 * ({@link AppForTests.autosave}), so nothing here waits. The real one, with
 * what it does when two texts differ, is `crates/open-notes`.
 *
 *     vi.mock("../../lib/ipc/liveNotesClient", async () => (await import("../../testing/appForTests")).liveNotesClient);
 */

const SAVED: NoteState = { isUnsaved: false, isAsking: false, isGone: false, error: null };

/** `ws/a.md`, or the whole path of a file outside a workspace. */
const keyOf = (file: TextFile): string => (file.kind === "external" ? file.path : `${file.workspaceId}/${file.relativePath}`);
const isAt = (key: string, place: string): boolean => key === place || key.startsWith(`${place}/`);

function split(key: string, content: string): { head: string; body: Text } {
  const body = isPlainTextPath(key) ? content : parseFrontmatter(content).body;
  return { head: content.slice(0, content.length - body.length), body: Text.of(body.split("\n")) };
}

let views = 0;

class NoteForTests {
  state = SAVED;
  version = 0;
  head: string;
  body: Text;
  onDisk: string;
  /** No view shows it, or the test that opened it is over. */
  isLetGo = false;
  tell: { news: (news: NoteNews) => void; state: (state: NoteState) => void } | null = null;

  constructor(
    readonly app: AppForTests,
    public key: string,
    content: string,
  ) {
    ({ head: this.head, body: this.body } = split(this.key, content));
    this.onDisk = content;
  }

  get content(): string {
    return this.head + this.body.toString();
  }

  stands(change: Partial<NoteState>): void {
    this.state = { ...this.state, ...change };
    this.tell?.state(this.state);
  }

  /** Text no view has typed takes the place of what is here. */
  replace(content: string): void {
    const next = split(this.key, content);
    const edits = ChangeSet.of({ from: 0, to: this.body.length, insert: next.body }, this.body.length);
    this.head = next.head;
    this.body = next.body;
    this.tell?.news({ from: this.version++, updates: [{ by: null, edits: edits.toJSON(), head: next.head }] });
  }

  async save(bringBack: boolean): Promise<NoteState> {
    await this.app.writing;
    const { isAsking, isGone, isUnsaved } = this.state;
    if (this.isLetGo || isAsking || (isGone && !bringBack) || (!isUnsaved && !isGone)) return this.state;
    if (this.app.saveError !== null) {
      this.stands({ error: this.app.saveError });
      return this.state;
    }
    this.onDisk = this.content;
    this.app.files.set(this.key, this.onDisk);
    this.app.saves.push([this.key, this.onDisk]);
    this.stands(SAVED);
    return this.state;
  }
}

export class AppForTests {
  readonly files = new Map<string, string>();
  /** Every save, as file and text. */
  readonly saves: [string, string][] = [];
  /** Why saving fails, while it does. */
  saveError: string | null = null;
  /** What each save waits for: a slow disk. */
  writing: Promise<void> = Promise.resolve();
  /** What opening a note fails with. */
  readError: Error | null = null;
  /** What opening a note waits for. */
  reading: Promise<void> = Promise.resolve();
  openings: string[] = [];
  private notes = new Map<string, NoteForTests>();

  reset(files: Record<string, string> = {}): void {
    this.files.clear();
    for (const note of this.notes.values()) note.isLetGo = true;
    this.notes.clear();
    this.saves.length = 0;
    this.openings = [];
    this.saveError = null;
    this.readError = null;
    this.writing = Promise.resolve();
    this.reading = Promise.resolve();
    for (const [key, content] of Object.entries(files)) this.files.set(key, content);
  }

  /** The files whose live copy is open. */
  get open(): string[] {
    return [...this.notes.keys()];
  }

  /** The text of an open note, saved or not. */
  live(key: string): string | undefined {
    return this.notes.get(key)?.content;
  }

  /** The app saves what is unsaved, as it does by itself after a moment. */
  async autosave(): Promise<number> {
    const states = await Promise.all([...this.notes.values()].map((note) => note.save(false)));
    return states.filter((state) => state.isUnsaved || state.isAsking).length;
  }

  /** Another program writes the file. The user is asked when they typed too. */
  changeOnDisk(key: string, content: string): void {
    this.files.set(key, content);
    const note = this.notes.get(key);
    if (!note) return;
    note.onDisk = content;
    if (note.state.isUnsaved) note.stands({ isAsking: true, isGone: false });
    else note.replace(content);
  }

  /** Another program deletes a file, or a folder and what is in it. */
  deleteOnDisk(place: string): void {
    for (const key of [...this.files.keys()]) if (isAt(key, place)) this.files.delete(key);
    for (const [key, note] of this.notes) if (isAt(key, place)) note.stands({ isGone: true });
  }

  move(from: string, to: string): void {
    for (const [key, content] of [...this.files]) {
      if (!isAt(key, from)) continue;
      this.files.delete(key);
      this.files.set(to + key.slice(from.length), content);
    }
    for (const [key, note] of [...this.notes]) {
      if (!isAt(key, from)) continue;
      this.notes.delete(key);
      note.key = to + key.slice(from.length);
      this.notes.set(note.key, note);
    }
  }

  async openNote(file: TextFile): Promise<LiveNote> {
    const key = keyOf(file);
    this.openings.push(key);
    await this.reading;
    if (this.readError) throw this.readError;
    const content = this.files.get(key);
    if (content === undefined) {
      throw new FileNotFoundError(`${key} is not there`);
    }
    const note = this.notes.get(key) ?? new NoteForTests(this, key, content);
    this.notes.set(key, note);
    const letGo = async () => {
      note.tell = null;
      if (!note.isLetGo) this.notes.delete(note.key);
      note.isLetGo = true;
    };
    const view = ++views;
    return {
      view,
      start: { version: note.version, head: note.head, body: note.body.toString() },
      state: note.state,
      push: async (version, edits) => this.push(note, view, version, edits),
      since: async () => ({ kind: "behind", updates: [] }),
      listen(news, state) {
        note.tell = { news, state };
        return () => {};
      },
      async setHead(head) {
        note.head = head;
        note.tell?.news({ from: note.version++, updates: [{ by: null, edits: ChangeSet.empty(note.body.length).toJSON(), head }] });
        note.stands({ isUnsaved: true });
      },
      save: ({ bringBack }) => note.save(bringBack),
      async resolve(keep: KeptText) {
        note.stands({ isAsking: false });
        if (keep === "mine") return note.save(false);
        note.replace(note.onDisk);
        note.stands(SAVED);
        return note.state;
      },
      async close() {
        await note.save(false);
        await letGo();
      },
      discard: letGo,
    };
  }

  private push(note: NoteForTests, view: number, version: number, edits: unknown[]): PushedEdits {
    // One view, so it is behind only by what the app itself has just told it.
    if (version !== note.version) return { kind: "behind", updates: [] };
    for (const edit of edits) note.body = ChangeSet.fromJSON(edit).apply(note.body);
    note.tell?.news({ from: note.version, updates: edits.map((edit) => ({ by: view, edits: edit })) });
    note.version += edits.length;
    note.stands({ isUnsaved: true });
    return { kind: "taken", version: note.version };
  }
}

export const app = new AppForTests();

export const liveNotesClient = {
  openLiveNote: (file: TextFile) => app.openNote(file),
  saveLiveNotes: () => app.autosave(),
  lookAtNoteFiles: async () => {},
};

/** The commands on files, for a test to wrap in `vi.fn`. */
export const fileCommands = {
  async createFile(workspaceId: string, path: string, content: string) {
    app.files.set(`${workspaceId}/${path}`, content);
    return { lastModifiedMs: 50 };
  },
  async renameFile(workspaceId: string, from: string, to: string) {
    app.move(`${workspaceId}/${from}`, `${workspaceId}/${to}`);
  },
  async moveFolder(workspaceId: string, from: string, to: string) {
    app.move(`${workspaceId}/${from}`, `${workspaceId}/${to}`);
    return true;
  },
  async deleteFile(workspaceId: string, path: string) {
    app.deleteOnDisk(`${workspaceId}/${path}`);
  },
  async deleteFolder(workspaceId: string, path: string) {
    app.deleteOnDisk(`${workspaceId}/${path}`);
    return null;
  },
};
