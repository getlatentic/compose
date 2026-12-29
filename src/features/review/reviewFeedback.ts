import { WHOLE_FILE, type WorkspaceChatMessage, type WorkspaceChatThread, type WorkspaceCreateSuggestion, type WorkspaceDeleteSuggestion, type WorkspaceDocumentSuggestion } from "../../app/workspace/types";
import { agentBlocks, type AgentEdit } from "./agentEdits";
import type { ReviewEditRef } from "./fileReviews";
import { appliedRecord, reviewBody, rewriteRecord, type ReviewRecord } from "./reviewRecord";

/**
 * What the writer took back out of the agent's edits since the agent last
 * heard about it, as a note for the next prompt. Without it the agent sees
 * its edit missing on the next turn, takes it for its own mistake, and
 * makes it again.
 */
export interface ReviewFeedback {
  readonly note: string;
  /** The edits the note tells of: record them once the prompt is sent. */
  readonly sent: readonly ReviewEditRef[];
}

/** Changes named one by one; the rest are counted. */
const MAX_LISTED_CHANGES = 12;
const MAX_QUOTE_CHARS = 80;
const CONTEXT_WORDS = 3;

type Verb = "undid" | "rejected";

/** One change the agent is told of, described only if it is listed. */
interface FeedbackItem {
  readonly ref: ReviewEditRef;
  readonly describe: () => string;
}

interface DroppedEdit {
  readonly ref: ReviewEditRef;
  readonly verb: Verb;
  readonly edit: AgentEdit;
}

/** A new file or a deletion the writer turned down from the chat card. */
function fileRejection(suggestion: WorkspaceCreateSuggestion | WorkspaceDeleteSuggestion, name: string): FeedbackItem[] {
  if (suggestion.status !== "rejected" || suggestion.review?.reported.includes(WHOLE_FILE)) return [];
  const path = `\`${name}\``;
  const line =
    suggestion.kind === "create"
      ? `- The writer rejected the new file you made, ${path}. It does not exist.`
      : `- The writer rejected your deletion of ${path}. The file is still there.`;
  return [{ ref: { reviewId: suggestion.id, key: WHOLE_FILE }, describe: () => line }];
}

function editItems(record: ReviewRecord, name: string): FeedbackItem[] {
  return unreportedDrops(record).map((drop) => ({ ref: drop.ref, describe: () => describeDrop(drop, name) }));
}

function suggestionItems(suggestion: WorkspaceDocumentSuggestion, name: string): FeedbackItem[] {
  if (suggestion.kind === "rewrite") return editItems(rewriteRecord(suggestion), name);
  if (suggestion.kind === "create" || suggestion.kind === "delete") return fileRejection(suggestion, name);
  return [];
}

/** What the next run calls a changed file, or null for one it does not reach. */
export type NameOfChange = (change: { workspaceId?: string; filePath: string }) => string | null;

function messageItems(message: WorkspaceChatMessage, nameOf: NameOfChange): FeedbackItem[] {
  const named = <Change extends { workspaceId?: string; filePath: string }>(change: Change, items: (change: Change, name: string) => FeedbackItem[]) => {
    const name = nameOf(change);
    return name === null ? [] : items(change, name);
  };
  return [
    ...(message.suggestions ?? []).flatMap((suggestion) => named(suggestion, suggestionItems)),
    ...(message.appliedChanges ?? [])
      .filter((change) => change.kind === "rewrite")
      .flatMap((change) => named(change, (applied, name) => editItems(appliedRecord(applied), name))),
  ];
}

function unreportedDrops(record: ReviewRecord): DroppedEdit[] {
  if (record.previewOmitted || record.originalText === null || record.newText === null) return [];
  const kept = new Set(record.review?.kept ?? []);
  const dropped = new Set(record.review?.dropped ?? []);
  const reported = new Set(record.review?.reported ?? []);
  const edits = agentBlocks(reviewBody(record.originalText), reviewBody(record.newText)).flatMap((block) => block.edits);
  return edits.flatMap((edit) => {
    const isDropped = dropped.has(edit.key) || (record.wholeRejected && !kept.has(edit.key));
    if (!isDropped || reported.has(edit.key)) return [];
    const verb: Verb = record.mode === "applied" ? "undid" : "rejected";
    return [{ ref: { reviewId: record.id, key: edit.key }, verb, edit }];
  });
}

function quote(text: string): string {
  const flat = text.replace(/\s+/g, " ").trim();
  const short = flat.length > MAX_QUOTE_CHARS ? `${flat.slice(0, MAX_QUOTE_CHARS - 1).trimEnd()}…` : flat;
  return `"${short}"`;
}

function trailingWords(text: string): string {
  const words = text.trim().split(/\s+/).filter(Boolean);
  return words.slice(-CONTEXT_WORDS).join(" ");
}

/** "added "(2006)" after "Braun and Clarke"", from the agent's side. */
function phrase(removed: string, added: string, before: string): string {
  const change = !removed.trim()
    ? `added ${quote(added)}`
    : !added.trim()
      ? `deleted ${quote(removed)}`
      : `replaced ${quote(removed)} with ${quote(added)}`;
  const context = trailingWords(before);
  return context ? `${change} after ${quote(context)}` : change;
}

function describeDrop(drop: DroppedEdit, name: string): string {
  const { removed, added, before } = drop.edit;
  return `- The writer ${drop.verb} your change to \`${name}\`: you had ${phrase(removed, added, before)}.`;
}

/** The note for the agent's next prompt, or null when nothing was undone or rejected since it last heard. */
export function reviewFeedbackFor(thread: WorkspaceChatThread, nameOf: NameOfChange = ({ filePath }) => filePath): ReviewFeedback | null {
  const items = thread.messages.flatMap((message) => messageItems(message, nameOf));
  if (items.length === 0) return null;
  const listed = items.slice(0, MAX_LISTED_CHANGES).map((item) => item.describe());
  const unlisted = items.length - listed.length;
  const lines = [
    "Since your last turn the writer took some of your edits back out:",
    ...listed,
    ...(unlisted > 0 ? [`- …and ${unlisted} more of your changes the writer undid or rejected.`] : []),
    "The writer chose this on purpose. Do not redo these changes unless the writer asks for them.",
  ];
  return { note: lines.join("\n"), sent: items.map((item) => item.ref) };
}

/** The user's message with the review note in front of it. */
export function withReviewFeedback(prompt: string, feedback: ReviewFeedback | null): string {
  return feedback ? `${feedback.note}\n\n${prompt}` : prompt;
}
