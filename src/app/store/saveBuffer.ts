import { FileConflictError } from "../../lib/ipc/filesClient";
import { markBufferConflict, markBufferSaved } from "../workspace/files";
import { writeBufferFor } from "./bufferIo";
import { updateWorkspace } from "./internals";
import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";

/** The write under way for each note. A second write that began before the
 *  first ended would expect the file as it was before both, and take the first
 *  for another program's. */
const writesUnderWay = new Map<string, Promise<unknown>>();

const keyOf = (workspaceId: string, path: string) => `${workspaceId}\n${path}`;

/** The writes of these notes under way, or null when there is none. Callers ask
 *  again after waiting, and take their turn with no await in between: another
 *  caller that waited may have begun first. */
function writesOf(keys: string[]): Promise<unknown> | null {
  const writes = keys.flatMap((key) => writesUnderWay.get(key) ?? []);
  return writes.length > 0 ? Promise.all(writes) : null;
}

/** Whether two paths are the same, or one is a folder the other is in. */
const touch = (a: string, b: string) => a === b || a.startsWith(`${b}/`) || b.startsWith(`${a}/`);

/** Resolves when no note or folder at `path`, inside it or around it is being
 *  written, moved or deleted here, and the store says how that ended. */
async function workEndedAt(key: string): Promise<void> {
  const work = () => writesOf([...writesUnderWay.keys()].filter((other) => touch(other, key)));
  for (let writes = work(); writes; writes = work()) await writes;
}

/** The file events waiting for work to end, in the order they came. */
const eventsWaiting = new Set<{ key: string; turn: Promise<void> }>();

/** Resolves when a file event at `path` may be applied: our own work there has
 *  ended, and so has the wait of each earlier event there. A folder's removal
 *  waits for more than a note's return, and would otherwise be heard after it. */
export async function eventTurn(workspaceId: string, path: string): Promise<void> {
  const key = keyOf(workspaceId, path);
  const earlier = [...eventsWaiting].filter((event) => touch(event.key, key)).map((event) => event.turn);
  const event = { key, turn: Promise.all(earlier).then(() => workEndedAt(key)) };
  eventsWaiting.add(event);
  try {
    await event.turn;
  } finally {
    eventsWaiting.delete(event);
  }
}

/** The open notes inside a folder. */
export function openNotesIn(get: WorkspaceStoreGet, workspaceId: string, folderPath: string): string[] {
  const workspace = get().workspaces.find((item) => item.id === workspaceId);
  return Object.keys(workspace?.fileContents ?? {}).filter((path) => path.startsWith(`${folderPath}/`));
}

/** A folder, and the notes inside it that have a write under way or could
 *  begin one, for {@link withoutWrites}. A closed note's last write may not have ended. */
export function writablePathsIn(get: WorkspaceStoreGet, workspaceId: string, folderPath: string): string[] {
  const inFolder = keyOf(workspaceId, `${folderPath}/`);
  const written = [...writesUnderWay.keys()].filter((key) => key.startsWith(inFolder));
  const paths = written.map((key) => key.slice(keyOf(workspaceId, "").length));
  return [...new Set([folderPath, ...openNotesIn(get, workspaceId, folderPath), ...paths])];
}

/** Runs `move`, which renames, moves or deletes these notes' files, with no
 *  write of them under way: one landing later would bring the old file back. */
export async function withoutWrites<T>(workspaceId: string, paths: string[], move: () => Promise<T>): Promise<T> {
  const keys = paths.map((path) => keyOf(workspaceId, path));
  for (let writes = writesOf(keys); writes; writes = writesOf(keys)) await writes;
  const moving = (async () => move())();
  const ended = moving.catch(() => undefined);
  for (const key of keys) writesUnderWay.set(key, ended);
  try {
    return await moving;
  } finally {
    for (const key of keys) writesUnderWay.delete(key);
  }
}

/**
 * Write an open note to its file and record the outcome on its buffer: saved,
 * or in conflict when the file changed under it. Throws when the write failed.
 *
 * A note in conflict is written only with `replaceOther`: the user has been
 * asked, and chose this text over the one another program put in the file.
 */
export async function saveBuffer(
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
  workspaceId: string,
  path: string,
  { replaceOther = false } = {},
): Promise<void> {
  const key = keyOf(workspaceId, path);
  for (let writes = writesOf([key]); writes; writes = writesOf([key])) await writes;
  const workspace = get().workspaces.find((item) => item.id === workspaceId);
  const buffer = workspace?.fileContents[path];
  if (!workspace || !buffer || (buffer.conflict && !replaceOther)) {
    return;
  }
  const write = writeBufferFor(workspace, path, buffer);
  writesUnderWay.set(key, write.catch(() => undefined));
  try {
    const { lastModifiedMs } = await write;
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspaceId, (item) =>
        markBufferSaved(item, path, buffer, lastModifiedMs),
      ),
    }));
  } catch (error) {
    if (error instanceof FileConflictError) {
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspaceId, (item) => markBufferConflict(item, path)),
      }));
    }
    throw error;
  } finally {
    writesUnderWay.delete(key);
  }
}

/** Saves what was typed while notes were moving to `paths`: a save that came
 *  due meanwhile was for the old path, and found nothing there to write. */
export function saveMoved(set: WorkspaceStoreSet, get: WorkspaceStoreGet, workspaceId: string, paths: string[]): void {
  const workspace = get().workspaces.find((item) => item.id === workspaceId);
  for (const path of paths) {
    // A note another program deleted is not brought back by its tab moving.
    const listed = workspace?.files.some((entry) => entry.relativePath === path);
    if (listed && workspace?.fileContents[path]?.dirty) {
      void saveBuffer(set, get, workspaceId, path).catch(() => undefined);
    }
  }
}
