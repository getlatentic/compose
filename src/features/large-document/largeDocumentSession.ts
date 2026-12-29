import { createPagedMarkdownView, type PagedMarkdownView, type PagedViewOptions } from "@latentic/live-markdown";

import { registerLargeDocumentSave } from "../../lib/editor/largeDocumentSaves";
import { openPagedFile, type OpenedPagedFile } from "../../lib/ipc/pagedClient";
import { TextOutdatedError } from "../../lib/workspace/fileErrors";
import { autosaveDelayMs, createPagedSaver, type PagedSaver, type SaveState } from "./pagedSaver";

/** A large file on screen. */
export type LargeDocumentState =
  | { status: "opening" }
  | { status: "failed"; message: string }
  | { status: "open"; save: SaveState };

export interface LargeDocumentSession {
  /** Writes the user's text over what another program put in the file. */
  keepMine(): void;
  /** Shows the file as it is on disk, dropping the edits not saved. */
  reload(): void;
  /** The file may have been changed by another program: with no edits here
   *  it is shown again, with edits the user is asked. */
  diskMayHaveChanged(): void;
  /** Saves, then lets go of the file. */
  dispose(): void;
}

/** The file, the view on it, and the saving of it: made and let go together. */
interface Shown {
  file: OpenedPagedFile;
  view: PagedMarkdownView;
  saver: PagedSaver;
  unregister(): void;
}

/** Where each large file was last scrolled to, as the byte at the top of
 *  its page: a tab opened again shows the place it was left at. Kept while
 *  the app runs. */
const lastPlace = new Map<string, number>();

/** How long the text must be left alone in another window before it is read
 *  again here. */
const CHANGED_ELSEWHERE_MS = 300;

const messageOf = (error: unknown, fallback: string): string => (error instanceof Error ? error.message : fallback);

/**
 * Shows the large file at `relativePath` in `parent`: opens it without
 * reading it, lets the user edit it a window at a time, and writes it some
 * time after each run of edits.
 */
export function openLargeDocument(
  parent: HTMLElement,
  workspaceId: string,
  relativePath: string,
  viewOptions: PagedViewOptions,
  onState: (state: LargeDocumentState) => void,
): LargeDocumentSession {
  let shown: Shown | null = null;
  let disposed = false;
  const place = `${workspaceId}\n${relativePath}`;
  /** Each open and each close waits for the one before: the backend is
   *  never asked to open a file it is still closing. */
  let work: Promise<void> = Promise.resolve();
  let changedElsewhere: ReturnType<typeof setTimeout> | undefined;

  const report = (save: SaveState): void => {
    if (!disposed) onState({ status: "open", save });
  };

  /** The view on the file as it is now, at the place it was left at. */
  function viewOf(file: OpenedPagedFile, saver: PagedSaver): PagedMarkdownView {
    const view = createPagedMarkdownView(parent, file.source, {
      ...viewOptions,
      startAt: lastPlace.get(place),
      onMove: (byte) => void lastPlace.set(place, byte),
      onEdit: saver.edited,
      onEditFailed: (error) => {
        const failed: SaveState = { status: "failed", message: messageOf(error, "An edit could not be made") };
        if (error instanceof TextOutdatedError) then(() => readAgain(failed, view));
        else report(failed);
      },
    });
    return view;
  }

  async function show(): Promise<void> {
    if (disposed) return;
    onState({ status: "opening" });
    const file = await openPagedFile(workspaceId, relativePath, readAgainSoon);
    if (disposed) return file.close();
    const saver = createPagedSaver({
      sent: async () => shown?.view.sent(),
      save: file.save,
      delayMs: autosaveDelayMs(file.source.size),
      onState: report,
    });
    shown = { file, view: viewOf(file, saver), saver, unregister: registerLargeDocumentSave(saver.saveNow) };
    saver.readAgain({ isSaved: file.isSaved() });
  }

  /** Shows the text as it now is, whichever window or program changed it.
   *  `refused` is what to say of an edit made in `outdated`: with that view
   *  gone already, the text was read again since. */
  async function readAgain(refused?: SaveState, outdated?: PagedMarkdownView): Promise<void> {
    if (!shown) return;
    const { file, saver, view } = shown;
    if (outdated === undefined || outdated === view) {
      // An edit that is refused says so itself.
      await view.sent().catch(() => undefined);
      // Gone before the refresh: its edits have places in the old text.
      view.destroy();
      await file.refresh();
      if (disposed) return;
      shown.view = viewOf(file, saver);
    }
    const text = { isSaved: file.isSaved(), refused };
    saver.readAgain(text);
    // Another window may have settled which text to keep.
    if (saver.isAsking() && !(await file.changedOnDisk())) saver.settledElsewhere(text);
  }

  /** Takes the file off the screen, and saves its edits. The view goes as
   *  soon as they are at the backend: the write of a long file is not waited
   *  for with it on screen. */
  async function hide(): Promise<void> {
    const leaving = shown;
    if (!leaving) return;
    leaving.saver.dispose();
    try {
      await leaving.view.sent();
    } finally {
      leaving.view.destroy();
    }
    try {
      await leaving.saver.saveNow();
    } finally {
      shown = null;
      leaving.unregister();
      await leaving.file.close();
    }
  }

  const then = (task: () => Promise<void>): void => {
    work = work.then(task).catch((error: unknown) => {
      if (!disposed) onState({ status: "failed", message: messageOf(error, "Could not open the file") });
    });
  };

  function readAgainSoon(): void {
    clearTimeout(changedElsewhere);
    changedElsewhere = setTimeout(() => then(() => readAgain()), CHANGED_ELSEWHERE_MS);
  }

  then(show);

  return {
    keepMine: () => void shown?.saver.keepMine(),
    reload: () =>
      then(async () => {
        await shown?.file.reload(true);
        await readAgain();
      }),
    diskMayHaveChanged: () =>
      then(async () => {
        if (!shown || !(await shown.file.changedOnDisk())) return;
        if (!shown.saver.isClean()) return shown.saver.conflicted();
        // Another window may have edits that are not saved, and is asked.
        if (await shown.file.reload()) await readAgain();
      }),
    dispose: () => {
      disposed = true;
      clearTimeout(changedElsewhere);
      then(hide);
    },
  };
}
