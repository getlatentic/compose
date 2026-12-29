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

  async function show(save: SaveState = { status: "saved" }): Promise<void> {
    if (disposed) return;
    onState({ status: "opening" });
    const file = await openPagedFile(workspaceId, relativePath, readAgainSoon);
    if (disposed) return file.close();
    const saver = createPagedSaver({ sent: () => view.sent(), save: file.save, delayMs: autosaveDelayMs(file.source.size), onState: report });
    const view = createPagedMarkdownView(parent, file.source, {
      ...viewOptions,
      startAt: lastPlace.get(place),
      onMove: (byte) => void lastPlace.set(place, byte),
      onEdit: saver.edited,
      onEditFailed: (error) => {
        const failed: SaveState = { status: "failed", message: messageOf(error, "An edit could not be made") };
        if (error instanceof TextOutdatedError) readAgain(failed);
        else report(failed);
      },
    });
    shown = { file, view, saver, unregister: registerLargeDocumentSave(saver.saveNow) };
    report(save);
  }

  /** Takes the file off the screen. Its edits are saved first, unless they
   *  are being dropped. The view goes as soon as its edits are at the
   *  backend: the write of a long file is not waited for with it on screen. */
  async function hide(discard: boolean): Promise<void> {
    const leaving = shown;
    shown = null;
    if (!leaving) return;
    leaving.saver.dispose();
    try {
      if (!discard) await leaving.view.sent();
    } finally {
      leaving.view.destroy();
    }
    try {
      if (!discard) await leaving.saver.saveNow();
    } finally {
      leaving.unregister();
      await leaving.file.close(discard);
    }
  }

  const then = (task: () => Promise<void>): void => {
    work = work.then(task).catch((error: unknown) => {
      if (!disposed) onState({ status: "failed", message: messageOf(error, "Could not open the file") });
    });
  };

  /** Shows the text as the other windows left it, at the same place. */
  function readAgain(save?: SaveState): void {
    clearTimeout(changedElsewhere);
    then(async () => {
      await hide(false);
      await show(save);
    });
  }

  function readAgainSoon(): void {
    clearTimeout(changedElsewhere);
    changedElsewhere = setTimeout(readAgain, CHANGED_ELSEWHERE_MS);
  }

  then(show);

  return {
    keepMine: () => void shown?.saver.keepMine(),
    reload: () =>
      then(async () => {
        await shown?.file.reload(true);
        await hide(true);
        await show();
      }),
    diskMayHaveChanged: () =>
      then(async () => {
        if (!shown || !(await shown.file.changedOnDisk())) return;
        if (!shown.saver.isClean()) return shown.saver.conflicted();
        // Another window may have edits that are not saved, and is asked.
        if (!(await shown.file.reload())) return;
        await hide(true);
        await show();
      }),
    dispose: () => {
      disposed = true;
      clearTimeout(changedElsewhere);
      then(() => hide(false));
    },
  };
}
