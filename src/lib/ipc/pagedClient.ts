import type { PagedSource, PagedWindow } from "@latentic/live-markdown";

import { isTauriRuntime } from "../runtime/desktopRuntime";
import { invokeFile } from "./filesClient";
import { listenHere } from "./windowsClient";

const PAGED_CHANGED_EVENT = "paged-changed";

/** A file open a window at a time: what the paged view reads and edits, and
 *  how to save it and let go of it. */
export interface OpenedPagedFile {
  source: PagedSource;
  /** The file on disk has every edit, whichever window made it, as of the
   *  open or the last `refresh`. */
  isSaved(): boolean;
  /** Takes the text as the other windows left it: edits go on from there. */
  refresh(): Promise<void>;
  /** Writes the file. A file another program changed since it was read is a
   *  `FileConflictError`, unless `overChanges` says to write over it. */
  save(overChanges?: boolean): Promise<void>;
  /** The file on disk is not the one last read or written here. */
  changedOnDisk(): Promise<boolean>;
  /** Takes the file as it is on disk, for every window. Edits not saved stay,
   *  and with them the text, unless `discard` says to drop them. Whether it
   *  was taken. */
  reload(discard?: boolean): Promise<boolean>;
  /** Lets go of the file. The backend saves its edits first. */
  close(): Promise<void>;
}

/** The text as it is after an edit. The next edit is made to that version. */
interface Edited {
  size: number;
  version: number;
}

interface Now extends Edited {
  isSaved: boolean;
}

interface Opened extends Now {
  id: number;
}

/** Opens a workspace file without reading it. The backend keeps it open
 *  until `close()`. `onChangedElsewhere` is told of each change another window
 *  makes to the text: from then on, edits made to it here are refused, until a
 *  `refresh`. The browser preview holds its files in memory and has none that
 *  open this way. */
export async function openPagedFile(workspaceId: string, relativePath: string, onChangedElsewhere: () => void): Promise<OpenedPagedFile> {
  if (!isTauriRuntime()) throw new Error("A file this large opens only in the desktop app");
  // Heard from before the file is open, so no change is missed in between.
  let id: number | null = null;
  const changedWhileOpening = new Set<number>();
  const stopListening = await listenHere<number>(PAGED_CHANGED_EVENT, (changed) => {
    if (id === null) changedWhileOpening.add(changed);
    else if (changed === id) onChangedElsewhere();
  });
  const opened = await invokeFile<Opened>("paged_open", { workspaceId, relativePath }).catch((error: unknown) => {
    stopListening();
    throw error;
  });
  id = opened.id;
  let now: Edited = opened;
  let isSaved = opened.isSaved;
  if (changedWhileOpening.has(id)) onChangedElsewhere();
  const read = (command: string, place: Record<string, number>): Promise<PagedWindow> => invokeFile<PagedWindow>(command, { id, ...place });
  return {
    source: {
      get size() {
        return now.size;
      },
      window: (around, target) => read("paged_window", { around, target }),
      windowFrom: (from, target) => read("paged_window_from", { from, target }),
      windowBefore: (end, target) => read("paged_window_before", { end, target }),
      edit: async (from, to, text) => {
        now = await invokeFile<Edited>("paged_edit", { id, version: now.version, from, to, text });
      },
    },
    isSaved: () => isSaved,
    refresh: async () => {
      const text = await invokeFile<Now>("paged_now", { id });
      now = text;
      isSaved = text.isSaved;
    },
    save: async (overChanges = false) => {
      await invokeFile("paged_save", { id, overChanges });
    },
    changedOnDisk: () => invokeFile<boolean>("paged_changed_on_disk", { id }),
    reload: (discard = false) => invokeFile<boolean>("paged_reload", { id, discard }),
    close: async () => {
      stopListening();
      await invokeFile<void>("paged_close", { id });
    },
  };
}
