import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useShallow } from "zustand/react/shallow";

import { indexOf, useIndexStore } from "../../app/store/indexStore";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { searchWorkspaceIndex } from "../../lib/ipc/indexClient";
import { bestOf, MAX_HITS, readinessOf, type FoundNote, type SearchedFolder } from "./folderSearch";

const TYPING_PAUSE_MS = 150;

type Outcome =
  | { readonly kind: "idle" }
  | { readonly kind: "searching" }
  | { readonly kind: "failed"; readonly error: string }
  | { readonly kind: "found"; readonly notes: readonly FoundNote[] };

/** The window's folders, and how far the index of each is. */
function useSearchedFolders(): SearchedFolder[] {
  const ids = useWorkspaceStore((state) => state.folderIds);
  const names = useWorkspaceStore(
    useShallow((state) => ids.map((id) => state.workspaces.find((workspace) => workspace.id === id)?.name ?? "")),
  );
  const indexes = useIndexStore(useShallow((state) => ids.map((id) => indexOf(state, id))));
  return useMemo(() => ids.map((id, at) => ({ id, name: names[at], index: indexes[at] })), [ids, names, indexes]);
}

/** Searches every folder of the window at once for `query`, while `isOpen`. */
export function useFolderSearch(isOpen: boolean, query: string) {
  const folders = useSearchedFolders();
  const words = query.trim();
  const outcome = useOutcome(folders, isOpen ? words : "");
  const rebuildIndex = useWorkspaceStore((state) => state.rebuildWorkspaceIndex);
  const retry = useCallback(() => {
    for (const { id, index } of folders) {
      if (index.state === "idle" || index.state === "failed") void rebuildIndex(id);
    }
  }, [folders, rebuildIndex]);

  // Opening search is a natural retry point, once per open: an index that never
  // built or failed recovers on its own rather than leaving a dead search box.
  const hasRetried = useRef(false);
  useEffect(() => {
    if (isOpen && !hasRetried.current && folders.length > 0) retry();
    hasRetried.current = isOpen && folders.length > 0;
  }, [isOpen, folders, retry]);

  return { folders, readiness: readinessOf(folders), outcome, hasWords: words !== "", retry };
}

function useOutcome(folders: readonly SearchedFolder[], words: string): Outcome {
  const [outcome, setOutcome] = useState<Outcome>({ kind: "idle" });
  useEffect(() => {
    const ready = folders.filter(({ index }) => index.state === "ready");
    if (!words || ready.length === 0) {
      setOutcome({ kind: "idle" });
      return;
    }
    let isCurrent = true;
    const timer = window.setTimeout(() => {
      setOutcome({ kind: "searching" });
      Promise.all(ready.map(async (folder) => ({ folder, hits: await searchWorkspaceIndex(folder.id, words, MAX_HITS) })))
        .then((found): Outcome => ({ kind: "found", notes: bestOf(found) }))
        .catch((error: unknown): Outcome => ({ kind: "failed", error: error instanceof Error ? error.message : "Search failed" }))
        .then((next) => {
          if (isCurrent) setOutcome(next);
        });
    }, TYPING_PAUSE_MS);
    return () => {
      isCurrent = false;
      window.clearTimeout(timer);
    };
  }, [folders, words]);
  return outcome;
}
