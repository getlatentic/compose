/**
 * Compose's own renames, moves and deletions, told from another program's. The
 * folder watch may report one before it has ended, and the store cannot tell
 * whose it was until then.
 */

const underWay = new Map<string, Promise<unknown>>();

const keyOf = (workspaceId: string, path: string) => `${workspaceId}\n${path}`;

/** Whether two paths are the same, or one is a folder the other is in. */
const touch = (a: string, b: string) => a === b || a.startsWith(`${b}/`) || b.startsWith(`${a}/`);

/** The work under way that `concerns` a path, or null when there is none.
 *  Ask again after waiting, and begin with no await in between: another that
 *  waited may have begun first. */
function workAt(concerns: (key: string) => boolean): Promise<unknown> | null {
  const works = [...underWay].flatMap(([key, work]) => (concerns(key) ? [work] : []));
  return works.length > 0 ? Promise.all(works) : null;
}

async function workEnded(concerns: (key: string) => boolean): Promise<void> {
  for (let work = workAt(concerns); work; work = workAt(concerns)) await work;
}

/** Runs `work`, which renames, moves or deletes the files or folders at
 *  `paths`, after the work under way there. */
export function asOwnWork<T>(workspaceId: string, paths: string[], work: () => Promise<T>): Promise<T> {
  return asOwnWorkAt(paths.map((path) => ({ workspaceId, path })), work);
}

/** The same, for work in more than one of the user's folders. */
export async function asOwnWorkAt<T>(places: { workspaceId: string; path: string }[], work: () => Promise<T>): Promise<T> {
  const keys = places.map(({ workspaceId, path }) => keyOf(workspaceId, path));
  const isHere = (key: string) => keys.includes(key);
  for (let earlier = workAt(isHere); earlier; earlier = workAt(isHere)) await earlier;
  const working = (async () => work())();
  const ended = working.catch(() => undefined);
  for (const key of keys) underWay.set(key, ended);
  try {
    return await working;
  } finally {
    for (const key of keys) underWay.delete(key);
  }
}

/** The file events not applied yet, in the order they came. */
const events = new Set<{ key: string; applied: Promise<unknown> }>();

/** Applies a file event at `path` once our own work there has ended, and the
 *  earlier events there are applied: a removal may take a save, and the note's
 *  return would otherwise be heard before it. */
export async function inTurn(workspaceId: string, path: string, apply: () => Promise<void>): Promise<void> {
  const key = keyOf(workspaceId, path);
  const earlier = [...events].filter((event) => touch(event.key, key)).map((event) => event.applied);
  const applying = Promise.all(earlier)
    .then(() => workEnded((other) => touch(other, key)))
    .then(apply);
  const event = { key, applied: applying.catch(() => undefined) };
  events.add(event);
  try {
    await applying;
  } finally {
    events.delete(event);
  }
}
