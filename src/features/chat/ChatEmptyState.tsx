import { ArrowRight, ChatBot } from "@carbon/react/icons";

import { isSameFile, type ChatFile } from "../../app/workspace/chatFiles";

/** A starting-point prompt. `readOnly` marks read-only-intent asks (summarize,
 * key points) that run in read-only mode — the harness refuses any write, so a
 * read-only ask can't change files. The user types a request manually for an
 * editable run. */
interface Suggestion {
  label: string;
  readOnly?: boolean;
}

/** Starting points offered when a chat has no messages. When a file is in
 * context they speak to it; otherwise they're workspace-level. */
const fileSuggestions = (file: string): Suggestion[] => [
  { label: `Summarize ${file}`, readOnly: true },
  { label: "Turn this into a table" },
  { label: "What are the key points?", readOnly: true },
];
const WORKSPACE_SUGGESTIONS: Suggestion[] = [
  { label: "Help me start a new document" },
  { label: "Brainstorm ideas for something I'm writing", readOnly: true },
  { label: "What can you help me do?", readOnly: true },
];

/** The part of a context item the empty state needs. */
export interface ContextFile extends ChatFile {
  label: string;
}

/** "Thesis", "Thesis and Reading", "Thesis, Reading and Journal". */
function inWords(names: readonly string[]): string {
  const last = names[names.length - 1];
  return names.length < 2 ? (last ?? "") : `${names.slice(0, -1).join(", ")} and ${last}`;
}

/**
 * The new-conversation empty state: the assistant mark, a heading, a line
 * naming the file currently in context, and a few suggested prompts. Pure
 * and props-driven — the parent supplies the files and the suggestion handler.
 */
export function ChatEmptyState({
  contextFile,
  folderNames,
  openFile,
  onUseSuggestion,
}: {
  /** The file attached as context, or null. It stays when another is opened. */
  contextFile: ContextFile | null;
  /** The folders the window shows. */
  folderNames: readonly string[];
  /** The file the editor shows. */
  openFile: ChatFile | null;
  /** Use a suggestion. `readOnly` runs read-only-intent prompts in read-only
   * mode; others prefill the composer for the user to send. */
  onUseSuggestion: (text: string, opts?: { readOnly?: boolean }) => void;
}) {
  // Name just the file, not its full workspace-relative path — a deep path
  // overflows the narrow panel (break-word CSS handles a long name on top).
  const contextFileName = contextFile ? contextFile.label.split("/").pop() || contextFile.label : null;
  const contextFileIsOpen = contextFile !== null && openFile !== null && isSameFile(contextFile, openFile);
  const notes = folderNames.length > 1 ? inWords(folderNames) : "this workspace";
  const suggestions = contextFileName
    ? fileSuggestions(contextFileIsOpen ? "this file" : contextFileName)
    : WORKSPACE_SUGGESTIONS;

  return (
    <div className="chat-empty">
      <span className="chat-empty__mark" aria-hidden>
        <ChatBot size={20} />
      </span>
      <h3 className="chat-empty__title">Ask the assistant</h3>
      <p className="chat-empty__hint">
        {contextFileName ? (
          <>
            I can already see <strong>{contextFileName}</strong>
            {contextFileIsOpen ? " — the file you’re viewing" : null}
            {!contextFileIsOpen && openFile ? ", not the file you’re viewing. Choose Add this file to include it" : null}.
            Ask anything, or start with one of these.
          </>
        ) : (
          <>I can read, edit, and organize the notes in {notes}. Start a draft, or try one of these.</>
        )}
      </p>
      <div className="chat-empty__suggestions">
        {suggestions.map((suggestion) => (
          <button
            type="button"
            key={suggestion.label}
            className="chat-empty__suggestion"
            onClick={() => onUseSuggestion(suggestion.label, { readOnly: suggestion.readOnly })}
          >
            <ArrowRight size={14} aria-hidden />
            <span>{suggestion.label}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
