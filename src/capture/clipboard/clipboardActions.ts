export interface ClipboardActions {
  /** Put what was picked back on the clipboard and close, to paste where the user was. */
  use(ids: string[]): void;
  /** Put what was picked into the quick note being written. */
  insert(ids: string[]): void;
  /** Start a new quick note with what was picked in it. */
  newNote(ids: string[]): void;
}
