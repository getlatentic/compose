import { ChangeSet } from "@codemirror/state";
import { SharedDocument } from "@latentic/live-markdown";
import { textChange } from "@latentic/live-markdown/codemirror/core/textDiff";

import { editorText } from "../editor/editorText";
import type { KeptText, LiveNote, NoteNews, NoteState } from "../ipc/liveNotesClient";

/** How long the text may be ahead of what the page is told, as one types. */
export const TOLD_AFTER_MS = 500;

export interface NoteChange {
  /** How the note stood with its file before. */
  readonly before: NoteState;
  /** Some of the new text was not typed in a window. */
  readonly isFromOutside: boolean;
}

const sameState = (a: NoteState, b: NoteState): boolean =>
  a.isUnsaved === b.isUnsaved && a.isAsking === b.isAsking && a.isGone === b.isGone && a.error === b.error;

/** `before` made into `after`, as the edit of one stretch. */
function edit(before: string, after: string): ChangeSet {
  return ChangeSet.of(textChange(before, after) ?? [], before.length);
}

/**
 * One note open in this window: its view of the live copy, the text its editor
 * shows, and how the note stands with its file. The app saves it.
 */
export class OpenNote {
  readonly document: SharedDocument;
  private standing: NoteState;
  private told: NoteState;
  private isFromOutside = false;
  private isDiscarded = false;
  private isOpen = false;
  /** The app could not be told of the last typing. */
  private hasFailed = false;
  private telling: ReturnType<typeof setTimeout> | undefined;

  /** `onChange` is told at once how the note stands, and soon what is typed. */
  constructor(
    private readonly live: LiveNote,
    private readonly onChange: (note: OpenNote, change: NoteChange) => void,
    onError: (error: unknown) => void,
  ) {
    this.standing = live.state;
    this.told = live.state;
    const { view, start, since } = live;
    const push: LiveNote["push"] = async (version, edits) => {
      const pushed = await live.push(version, edits);
      this.hasFailed = false;
      return pushed;
    };
    const listen = (onNews: (news: NoteNews) => void) =>
      live.listen(
        (news) => {
          this.isFromOutside ||= news.updates.some(({ by }) => by === null);
          onNews(news);
          this.tellSoon();
        },
        (state) => this.stands(state),
      );
    this.document = new SharedDocument({ view, start, push, since, listen }, {
      onHead: () => this.refresh(),
      onError: (error) => {
        this.hasFailed = true;
        onError(error);
      },
    });
    // It is read, and goes on in step, before an editor shows it.
    this.document.stateFor({}, () => []);
    this.isOpen = true;
  }

  /** The front matter, as it is in {@link content}. */
  get head(): string {
    return editorText(this.document.head);
  }

  /** The whole text of the file, with what is typed so far, and "\n" for every
   *  line break. The app keeps the ones the file has. */
  get content(): string {
    return this.head + this.document.body;
  }

  get state(): NoteState {
    return this.standing;
  }

  get isUnsaved(): boolean {
    return this.standing.isUnsaved || !this.document.isSettled;
  }

  /** Closing it now would not put its text in its file. */
  get isStuck(): boolean {
    const { isAsking, isGone, error } = this.standing;
    const isUnsent = this.hasFailed && !this.document.isSettled;
    return isAsking || isUnsent || (this.isUnsaved && (isGone || error !== null));
  }

  /** Tells at once what is typed so far. */
  refresh(): void {
    if (!this.isOpen) return;
    clearTimeout(this.telling);
    this.telling = undefined;
    const change: NoteChange = { before: this.told, isFromOutside: this.isFromOutside };
    this.told = this.standing;
    this.isFromOutside = false;
    this.onChange(this, change);
  }

  /** Makes in it what turned `before`, a text of this file, into `after`. */
  takeTyping(before: string, after: string): void {
    const typed = edit(before, after);
    if (typed.empty) return;
    this.document.edit(typed.map(edit(before, this.document.body)));
  }

  /** Changes a stretch of {@link content} below the front matter. */
  replace({ from, to, insert }: { from: number; to: number; insert: string }): void {
    const { length } = this.head;
    this.document.edit({ from: from - length, to: to - length, insert });
    this.refresh();
  }

  /** Saves it now, and says how it stands. A deleted file comes back only with
   *  `bringBack`. */
  async save({ bringBack = false } = {}): Promise<NoteState> {
    return this.toldOf(() => this.live.save({ bringBack }));
  }

  async setHead(head: string): Promise<void> {
    await this.live.setHead(head);
  }

  /** The user chose which text to keep. */
  async resolve(keep: KeptText): Promise<NoteState> {
    return this.toldOf(() => this.live.resolve(keep));
  }

  /** The page has the text that came of it by the end. How the note stands is
   *  told by event: this answer may come after a newer one. */
  private async toldOf(act: () => Promise<NoteState>): Promise<NoteState> {
    await this.document.settle();
    const state = await act();
    await this.document.settle();
    this.refresh();
    return state;
  }

  /** The user wants none of what is unsaved: {@link close} is to drop it. */
  discard(): void {
    this.isDiscarded = true;
  }

  /** Saves it and lets it go. Gives why it could not be saved. */
  async close(): Promise<string | null> {
    clearTimeout(this.telling);
    this.isOpen = false;
    if (this.isDiscarded) {
      this.document.close();
      await this.live.discard();
      return null;
    }
    const { error } = await this.save();
    const { isSettled } = this.document;
    this.document.close();
    await this.live.close();
    return error ?? (isSettled ? null : "the last of what you typed did not reach the app");
  }

  private stands(state: NoteState): void {
    if (sameState(state, this.standing)) return;
    this.standing = state;
    this.refresh();
  }

  private tellSoon(): void {
    if (this.isOpen) this.telling ??= setTimeout(() => this.refresh(), TOLD_AFTER_MS);
  }
}
