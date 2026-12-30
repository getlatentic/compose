import { FileConflictError } from "../../lib/workspace/fileErrors";

/** Where a large file's edits are. */
export type SaveState =
  | { status: "saved" }
  | { status: "edited" }
  | { status: "saving" }
  /** Another program changed the file: nothing is written until the user
   *  says which text to keep. `error`: why their answer was not done. */
  | { status: "conflict"; error?: string }
  | { status: "failed"; message: string };

export interface PagedSaverOptions {
  /** Resolves when every edit made so far is at the backend. */
  sent(): Promise<void>;
  save(overChanges: boolean): Promise<void>;
  /** How long after the last edit the file is written. */
  delayMs: number;
  onState(state: SaveState): void;
}

export interface PagedSaver {
  /** The user edited the text. */
  edited(): void;
  /** Writes the file now if it has edits, and resolves when it is written
   *  or could not be. */
  saveNow(): Promise<void>;
  /** Writes the file over what another program put there. */
  keepMine(): Promise<void>;
  /** Another program changed the file while it had edits here. */
  conflicted(): void;
  /** The user is asked which text to keep. */
  isAsking(): boolean;
  /** The text was read again. */
  readAgain(text: TextReadAgain): void;
  /** Another window settled which text to keep: it is the one read again. */
  settledElsewhere(text: TextReadAgain): void;
  /** No edit is waiting to be written. */
  isClean(): boolean;
  dispose(): void;
}

export interface TextReadAgain {
  /** The file on disk has all of it. */
  isSaved: boolean;
  /** What to say of an edit that was not made. */
  refused?: SaveState;
}

/** A save rewrites the whole file, so a longer file is saved less often:
 *  a second after the last edit up to 50 MB, two minutes at 6 GB and over. */
export function autosaveDelayMs(sizeBytes: number): number {
  return Math.min(120_000, Math.max(1_000, Math.round(sizeBytes / 50_000)));
}

/** Writes a large file some time after its last edit, one write at a time. */
export function createPagedSaver({ sent, save, delayMs, onState }: PagedSaverOptions): PagedSaver {
  let edits = false;
  let conflict = false;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let writing: Promise<void> | null = null;

  const stopTimer = (): void => {
    if (timer !== null) clearTimeout(timer);
    timer = null;
  };

  /** One write. Edits made while it runs stay marked, and are written by
   *  the next. */
  async function write(overChanges: boolean): Promise<void> {
    edits = false;
    onState({ status: "saving" });
    try {
      await sent();
      await save(overChanges);
      conflict = false;
      onState(edits ? { status: "edited" } : { status: "saved" });
      if (edits) writeLater();
    } catch (error) {
      edits = true;
      const isConflict = error instanceof FileConflictError;
      const message = error instanceof Error ? error.message : "Could not save the file";
      // Asked still when their answer could not be done.
      conflict ||= isConflict;
      if (!conflict) onState({ status: "failed", message });
      else onState(isConflict ? { status: "conflict" } : { status: "conflict", error: message });
    }
  }

  function written(overChanges: boolean): Promise<void> {
    stopTimer();
    const after = writing ?? Promise.resolve();
    const next: Promise<void> = after.then(() => write(overChanges)).finally(() => {
      if (writing === next) writing = null;
    });
    writing = next;
    return next;
  }

  function edited(): void {
    edits = true;
    if (conflict) return;
    if (writing === null) onState({ status: "edited" });
    writeLater();
  }

  function writeLater(): void {
    stopTimer();
    timer = setTimeout(() => void written(false), delayMs);
  }

  function readAgain({ isSaved, refused }: TextReadAgain): void {
    stopTimer();
    edits = false;
    if (isSaved) conflict = false;
    if (conflict) return onState({ status: "conflict" });
    // The window whose edit came first writes it.
    if (refused) onState(refused);
    else if (isSaved) onState({ status: "saved" });
    else edited();
  }

  return {
    edited,
    async saveNow() {
      if (writing !== null) await writing;
      if (edits && !conflict) await written(false);
    },
    keepMine: () => written(true),
    conflicted() {
      stopTimer();
      conflict = true;
      onState({ status: "conflict" });
    },
    isAsking: () => conflict,
    readAgain,
    settledElsewhere(text) {
      conflict = false;
      // Typed since it was read again.
      if (edits) edited();
      else readAgain(text);
    },
    isClean: () => !edits && writing === null,
    dispose: stopTimer,
  };
}
