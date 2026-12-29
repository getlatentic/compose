import { EditorState } from "@codemirror/state";
import { fileText, keepLineEndings, parseFrontmatter } from "@latentic/live-markdown";

import { fileKey, type ChatFile } from "../../app/workspace/chatFiles";
import type { Workspace, WorkspaceDocumentSuggestion, WorkspaceRewriteSuggestion } from "../../app/workspace/types";
import { editorText } from "../../lib/editor/editorText";
import type { SandboxFile } from "../../lib/ipc/harnessRunClient";
import { fileReviewOf, rewriteRecord } from "./reviewRecord";
import { liveEdits, type FileReview } from "./liveEdits";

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

/** `body` with every undecided edit of `review` taken, in the line endings it has. */
function withEditsTaken(body: string, review: FileReview): string {
  const note = EditorState.create({ doc: body, extensions: keepLineEndings(body) });
  const changes = liveEdits(review, note.doc.toString()).map(({ from, to, replacement }) => ({ from, to, insert: replacement }));
  return fileText(note.update({ changes }).state);
}

/** Each closed note's text as it is on disk now, by {@link fileKey}. */
export type NoteTexts = ReadonlyMap<string, string>;

function hasDecisions(suggestion: WorkspaceRewriteSuggestion): boolean {
  return (suggestion.review?.kept.length ?? 0) + (suggestion.review?.dropped.length ?? 0) > 0;
}

/**
 * A rewrite as the sandbox should hold it: the note as it is now with every
 * still-undecided edit accepted. Accepted edits are already in the note and
 * rejected ones stay out. Untouched since the run, that is the proposal
 * itself. Once the writer has decided an edit, only the note's current text
 * can say what stays out; without it the proposal is not carried (`null`),
 * so a rejected edit is never offered again.
 */
function rewriteContent(suggestion: WorkspaceRewriteSuggestion, live: string | undefined): string | null {
  if (suggestion.originalText === null || suggestion.newText === null) return null;
  const decided = hasDecisions(suggestion);
  if (!decided && (live === undefined || editorText(live) === editorText(suggestion.originalText))) return suggestion.newText;
  if (live === undefined) return null;
  const { body } = parseFrontmatter(live);
  if (!live.endsWith(body)) return decided ? null : suggestion.newText;
  const review = fileReviewOf(rewriteRecord(suggestion), "");
  if (!review) return null;
  return live.slice(0, live.length - body.length) + withEditsTaken(body, review);
}

/** A waiting proposal, and the folder its file is in. */
interface Waiting {
  readonly suggestion: WorkspaceDocumentSuggestion;
  readonly folder: Workspace;
}

function sandboxFile({ suggestion, folder }: Waiting, notes: NoteTexts): SandboxFile | null {
  const file = { workspaceId: folder.id, relativePath: suggestion.filePath };
  switch (suggestion.kind) {
    case "create":
      return suggestion.newText === null ? null : { ...file, content: suggestion.newText };
    case "delete":
      return { ...file, content: null };
    case "rewrite": {
      const key = fileKey({ workspaceId: folder.id, path: suggestion.filePath });
      const content = rewriteContent(suggestion, folder.fileContents[suggestion.filePath]?.content ?? notes.get(key));
      return content === null ? null : { ...file, content };
    }
    default:
      return null;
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
 * The notes whose text {@link waitingProposals} needs and no open tab holds:
 * a decided rewrite of a note whose tab was closed. The caller reads them
 * from disk and passes them in.
 */
export function notesToRead(chat: Workspace, folders: readonly Workspace[] = [chat]): ChatFile[] {
  return newestWaiting(chat, folders)
    .filter(({ suggestion, folder }) => {
      const isDecided = suggestion.kind === "rewrite" && hasDecisions(suggestion);
      return isDecided && folder.fileContents[suggestion.filePath] === undefined;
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
