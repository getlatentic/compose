import { EditorState } from "@codemirror/state";
import { fileText, keepLineEndings, parseFrontmatter } from "@latentic/live-markdown";

import { fileKey, type ChatFile } from "../../app/workspace/chatFiles";
import type { Workspace, WorkspaceDocumentSuggestion, WorkspaceRewriteSuggestion } from "../../app/workspace/types";
import { editorText } from "../../lib/editor/editorText";
import type { SandboxFile } from "../../lib/ipc/harnessRunClient";
import { fileReviewOf, rewriteRecord } from "./reviewRecord";
import { liveEdits, undecidedCount, type FileReview } from "./liveEdits";

/**
 * The proposals of earlier runs still waiting for the writer, as the files a
 * new run's sandbox should start with, and the suggestions the new run's own
 * proposal will carry forward once it lands.
 */
export interface WaitingProposals {
  readonly files: readonly SandboxFile[];
  readonly suggestionIds: readonly string[];
}

export const NO_WAITING_PROPOSALS: WaitingProposals = { files: [], suggestionIds: [] };

/** `body` with every undecided edit of `review` taken, in the line endings it has,
 *  or null where the writer has since rewritten what one of them changes. */
function withEditsTaken(body: string, review: FileReview): string | null {
  const note = EditorState.create({ doc: body, extensions: keepLineEndings(body) });
  const edits = liveEdits(review, note.doc.toString());
  if (edits.length < undecidedCount(review)) return null;
  const changes = edits.map(({ from, to, replacement }) => ({ from, to, insert: replacement }));
  return fileText(note.update({ changes }).state);
}

/** Each closed note's text as it is on disk now, by {@link fileKey}. */
export type NoteTexts = ReadonlyMap<string, string>;

function hasDecisions(suggestion: WorkspaceRewriteSuggestion): boolean {
  return (suggestion.review?.kept.length ?? 0) + (suggestion.review?.dropped.length ?? 0) > 0;
}

/** The front matter of a note, which the edits of a review leave out. */
function headOf(text: string): string {
  return text.slice(0, text.length - parseFrontmatter(text).body.length);
}

/** The front matter for the sandbox, or null where the writer and the agent both
 *  changed it. */
function headWithEdits(live: string, { originalText, newText }: { originalText: string; newText: string }): string | null {
  const [now, before, after] = [live, originalText, newText].map((text) => editorText(headOf(text)));
  if (before === after || now === after) return headOf(live);
  return now === before ? headOf(newText) : null;
}

/**
 * A rewrite as the sandbox should hold it: the note as it is now with every
 * still-undecided edit accepted. Accepted edits are already in the note and
 * rejected ones stay out. Untouched since the run, that is the proposal
 * itself. Null, to leave the proposal waiting by itself, where the note is gone
 * or an edit has no place in it any more.
 */
function rewriteContent(suggestion: WorkspaceRewriteSuggestion, live: string | undefined): string | null {
  const { originalText, newText } = suggestion;
  if (originalText === null || newText === null || live === undefined) return null;
  if (!hasDecisions(suggestion) && editorText(live) === editorText(originalText)) return newText;
  const { body } = parseFrontmatter(live);
  const review = fileReviewOf(rewriteRecord(suggestion), "");
  const head = headWithEdits(live, { originalText, newText });
  if (!live.endsWith(body) || !review || head === null) return null;
  const edited = withEditsTaken(body, review);
  return edited === null ? null : head + edited;
}

/** A waiting proposal, and the folder its file is in. */
interface Waiting {
  readonly suggestion: WorkspaceDocumentSuggestion;
  readonly folder: Workspace;
}

/** Null for one that is not carried: the new run would start from a file that is
 *  not the one the proposal was made for. */
function sandboxFile({ suggestion, folder }: Waiting, notes: NoteTexts): SandboxFile | null {
  // One in doubt would lose its warning. And a new spelling is not in a text.
  if (suggestion.kind === "replace" || suggestion.stale) return null;
  if (suggestion.kind === "rewrite" && suggestion.renamedFrom) return null;
  const file = { workspaceId: folder.id, relativePath: suggestion.filePath };
  const live = folder.fileContents[file.relativePath]?.content ?? notes.get(fileKey({ workspaceId: folder.id, path: file.relativePath }));
  switch (suggestion.kind) {
    case "create": {
      const isTaken = live !== undefined || folder.files.some(({ relativePath }) => relativePath === file.relativePath);
      return isTaken || suggestion.newText === null ? null : { ...file, content: suggestion.newText };
    }
    case "delete": {
      const isSame = live !== undefined && suggestion.originalText !== null && editorText(live) === editorText(suggestion.originalText);
      return isSame ? { ...file, content: null } : null;
    }
    case "rewrite": {
      const content = rewriteContent(suggestion, live);
      return content === null ? null : { ...file, content };
    }
  }
}

/** The newest proposal waiting for each file of the run's `folders`. */
function newestWaiting(chat: Workspace, folders: readonly Workspace[]): Waiting[] {
  const newestByFile = new Map<string, Waiting>();
  for (const suggestion of chat.chatThread.messages.flatMap((message) => message.suggestions ?? [])) {
    const folderId = suggestion.workspaceId ?? chat.id;
    const folder = folders.find((item) => item.id === folderId);
    if (folder && suggestion.status === "pending" && suggestion.kind !== "replace") {
      newestByFile.set(fileKey({ workspaceId: folderId, path: suggestion.filePath }), { suggestion, folder });
    }
  }
  return [...newestByFile.values()];
}

/**
 * The notes whose text {@link waitingProposals} needs and no open tab holds. The
 * caller reads them from disk and passes them in.
 */
export function notesToRead(chat: Workspace, folders: readonly Workspace[] = [chat]): ChatFile[] {
  return newestWaiting(chat, folders)
    .filter(({ suggestion, folder }) => {
      const hasText = suggestion.kind === "create" ? suggestion.newText !== null : suggestion.originalText !== null;
      return hasText && folder.fileContents[suggestion.filePath] === undefined;
    })
    .map(({ suggestion, folder }) => ({ workspaceId: folder.id, path: suggestion.filePath }));
}

/**
 * One waiting proposal per file, the newest: a new run's proposal carries
 * it forward. An older one for the same file is left as it is rather than
 * merged, so nothing is lost if the two overlap.
 */
export function waitingProposals(
  chat: Workspace,
  notes: NoteTexts = new Map(),
  folders: readonly Workspace[] = [chat],
): WaitingProposals {
  const files: SandboxFile[] = [];
  const suggestionIds: string[] = [];
  for (const waiting of newestWaiting(chat, folders)) {
    const file = sandboxFile(waiting, notes);
    if (!file) continue;
    files.push(file);
    suggestionIds.push(waiting.suggestion.id);
  }
  return files.length > 0 ? { files, suggestionIds } : NO_WAITING_PROPOSALS;
}
