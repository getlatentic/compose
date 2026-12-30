import type { Virtualizer } from "@tanstack/react-virtual";
import { useCallback, useEffect, useRef, useState } from "react";

import { useWorkspaceStore } from "../../app/workspaceStore";
import { ancestorFolders } from "./treeModel";
import { placeKey, rowKey, type ShownFolder, type TreeRow } from "./shownRows";

/** A note or folder in one of the shown folders. */
export interface Place {
  readonly folderId: string;
  /** Empty for none. */
  readonly path: string;
}

/** The folder's note whose folders should be open. `active` is blank while an
 *  external file holds focus, but the folder's own open note is still what its
 *  folders should be showing. */
function noteToShow(folderId: string, active: Place): string {
  if (active.folderId === folderId && active.path) return active.path;
  return useWorkspaceStore.getState().workspaces.find((item) => item.id === folderId)?.activeFilePath ?? "";
}

const foldersAround = ({ folderId, path }: Place) => ancestorFolders(path).map((folder) => placeKey(folderId, folder));

const openAtFirst = (folders: readonly ShownFolder[], active: Place) =>
  folders.flatMap(({ id }) => foldersAround({ folderId: id, path: noteToShow(id, active) }));

const toggled = (keys: ReadonlySet<string>, key: string) => {
  const next = new Set(keys);
  if (!next.delete(key)) next.add(key);
  return next;
};

/**
 * Which folders are open. Folders start closed, so a workspace opens showing
 * its top level plus the folders around the open note; seeded from that note
 * rather than opened a frame later, which would move every row below it.
 * One that comes to be shown is seeded too; the writer's own opening and
 * closing is left alone.
 */
export function useOpenFolders(shown: readonly ShownFolder[], active: Place) {
  const [open, setOpen] = useState<ReadonlySet<string>>(() => new Set(openAtFirst(shown, active)));
  const [folded, setFolded] = useState<ReadonlySet<string>>(() => new Set());
  const seeded = useRef<ReadonlySet<string>>(new Set(shown.map(({ id }) => id)));
  useEffect(() => {
    const ready = shown.filter(({ id, files, folders }) => seeded.current.has(id) || files.length + folders.length > 0);
    const fresh = ready.filter(({ id }) => !seeded.current.has(id));
    const isGone = [...seeded.current].some((id) => !shown.some((folder) => folder.id === id));
    if (fresh.length === 0 && !isGone) return;
    seeded.current = new Set(ready.map(({ id }) => id));
    setOpen((previous) => {
      const stays = [...previous].filter((key) => shown.some(({ id }) => key.startsWith(placeKey(id, ""))));
      return new Set([...stays, ...openAtFirst(fresh, active)]);
    });
  }, [shown, active]);

  const toggleFolder = useCallback(
    (path: string, folderId: string) => setOpen((previous) => toggled(previous, placeKey(folderId, path))),
    [],
  );
  const toggleFolded = useCallback((folderId: string) => setFolded((previous) => toggled(previous, folderId)), []);
  const showPlace = useCallback((place: Place) => {
    setFolded((previous) => (previous.has(place.folderId) ? toggled(previous, place.folderId) : previous));
    setOpen((previous) => {
      const around = foldersAround(place);
      return around.every((key) => previous.has(key)) ? previous : new Set([...previous, ...around]);
    });
  }, []);
  return { open, folded, toggleFolder, toggleFolded, showPlace };
}

/**
 * Bring a row into view when it becomes the target: open the folders around
 * it now, scroll once the rows include it. Remembering the target between
 * the two steps keeps an unrelated open or close, which also changes the
 * rows, from scrolling back to it.
 */
export function useRevealRow(
  { folderId, path }: Place,
  type: "file" | "folder",
  rows: readonly TreeRow[],
  virtualizer: Virtualizer<HTMLElement, Element>,
  showPlace: (place: Place) => void,
) {
  const pending = useRef<string | null>(null);
  useEffect(() => {
    if (!path) return;
    pending.current = `${type}:${placeKey(folderId, path)}`;
    showPlace({ folderId, path });
  }, [folderId, path, type, showPlace]);
  useEffect(() => {
    const target = pending.current;
    if (!target) return;
    const index = rows.findIndex((row) => rowKey(row) === target);
    if (index >= 0) {
      virtualizer.scrollToIndex(index, { align: "auto" });
      pending.current = null;
    }
  }, [folderId, path, rows, virtualizer]);
}
