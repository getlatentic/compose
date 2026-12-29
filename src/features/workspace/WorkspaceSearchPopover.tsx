import { useCallback, useEffect, useRef, useState, type ChangeEvent, type MouseEvent } from "react";
import { Search } from "lucide-react";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { useUiStore } from "../../app/store/uiStore";
import { leftOut, type FoundNote } from "./folderSearch";
import { useFolderSearch } from "./useFolderSearch";

const stopClick = (event: MouseEvent) => event.stopPropagation();

/** The search over the notes of every folder the window shows. It closes on
 *  Esc, a click outside, or choosing a note. */
export function WorkspaceSearchPopover() {
  const isOpen = useUiStore((state) => state.searchOpen);
  const close = useUiStore((state) => state.closeSearch);
  return isOpen ? <SearchDialog onClose={close} /> : null;
}

function SearchDialog({ onClose }: { onClose: () => void }) {
  const [query, setQuery] = useState("");
  const search = useFolderSearch(true, query);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const isReady = search.readiness.kind === "ready";
  // A field that cannot be typed in yet takes no focus either.
  useEffect(() => inputRef.current?.focus(), [isReady]);
  useEscape(onClose);
  const type = useCallback((event: ChangeEvent<HTMLInputElement>) => setQuery(event.target.value), []);

  return (
    <div className="search-popover-backdrop" role="presentation" onClick={onClose}>
      <div className="search-popover" role="dialog" aria-label="Search workspace" onClick={stopClick}>
        <label className="search-popover__field">
          <Search size={16} aria-hidden />
          <input
            ref={inputRef}
            type="text"
            placeholder={search.readiness.kind === "noFolder" ? "Open a folder to search" : "Search your notes…"}
            value={query}
            disabled={!isReady}
            onChange={type}
            aria-label="Search workspace"
          />
        </label>
        <div className="search-popover__results">
          <SearchResults search={search} onClose={onClose} />
        </div>
      </div>
    </div>
  );
}

function useEscape(run: () => void): void {
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") run();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [run]);
}

const Message = ({ children }: { children: string }) => <p className="search-popover__message">{children}</p>;

function SearchResults({ search, onClose }: { search: ReturnType<typeof useFolderSearch>; onClose: () => void }) {
  const { folders, readiness, outcome, hasWords, retry } = search;
  if (readiness.kind === "failed") return <IndexFailed error={readiness.error} onRetry={retry} />;
  if (readiness.kind === "indexing") return <Message>Indexing your notes…</Message>;
  if (outcome.kind === "failed") return <Message>{outcome.error}</Message>;
  if (outcome.kind === "searching") return <Message>Searching…</Message>;
  const missing = leftOut(folders);
  if (outcome.kind === "idle" || !hasWords) return <Message>{missing ?? "Start typing to search your notes."}</Message>;
  return (
    <>
      {outcome.notes.length === 0 ? <Message>No matches</Message> : null}
      {outcome.notes.map((note) => (
        <SearchResult key={`${note.folderId}:${note.hit.docId}:${note.hit.ranges[0]?.start ?? 0}`} note={note} onClose={onClose} />
      ))}
      {missing ? <Message>{missing}</Message> : null}
    </>
  );
}

function IndexFailed({ error, onRetry }: { error: string | null; onRetry: () => void }) {
  return (
    <div className="search-popover__message">
      <p>Couldn't build the search index.</p>
      {error ? <p className="search-popover__detail">{error}</p> : null}
      <button type="button" className="search-popover__retry" onClick={onRetry}>
        Try again
      </button>
    </div>
  );
}

function SearchResult({ note, onClose }: { note: FoundNote; onClose: () => void }) {
  const { folderId, folderName, hit } = note;
  const selectFile = useWorkspaceStore((state) => state.selectFile);
  const openNote = useCallback(() => {
    void selectFile(hit.path, folderId);
    onClose();
  }, [selectFile, hit.path, folderId, onClose]);
  return (
    <button type="button" className="search-popover__result" onClick={openNote}>
      <span className="search-popover__result-title">{hit.title}</span>
      <span className="search-popover__result-path">{folderName ? `${folderName} › ${hit.path}` : hit.path}</span>
      <span className="search-popover__result-snippet">{hit.snippet}</span>
    </button>
  );
}
