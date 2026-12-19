import type { ClipboardEntry, ClipboardSummary, QuickNote, QuickNoteView } from "./captureApi";

/** What was picked, oldest copy first, which is the order a note gathers them in. */
export function inCopyOrder(items: readonly ClipboardSummary[], pickedIds: readonly string[]): string[] {
  const picked = new Set(pickedIds);
  return items
    .filter((item) => picked.has(item.id))
    .sort((one, other) => one.copiedAt - other.copiedAt)
    .map((item) => item.id);
}

export interface PinRequest {
  ids: string[];
  pinned: boolean;
}

/** Pinning a gathering pins all of it, unless all of it is pinned already; `null` when nothing is picked. */
export function pinRequest(items: readonly ClipboardSummary[], pickedIds: readonly string[]): PinRequest | null {
  const picked = items.filter((item) => pickedIds.includes(item.id));
  if (picked.length === 0) return null;
  return { ids: picked.map((item) => item.id), pinned: picked.some((item) => !item.pinned) };
}

/** The note `step` away from the active one, or `null` at either end of the list. */
export function neighbourNoteId(notes: readonly QuickNote[], activeId: string | null, step: number): string | null {
  const index = notes.findIndex((note) => note.id === activeId);
  return notes[index + step]?.id ?? null;
}

export type NewNoteIntent = "blank" | "fromClips" | null;

/** What ⌘N means: a blank note in the notes, a note made of the picked copies in the clipboard. */
export function newNoteIntent(view: QuickNoteView, pickedCount: number): NewNoteIntent {
  if (view === "clipboard") return pickedCount > 0 ? "fromClips" : null;
  return "blank";
}

export interface GatheredClips {
  parts: string[];
  hasImage: boolean;
}

interface GatherRequests {
  entry: (id: string) => Promise<ClipboardEntry | null>;
  toMarkdown: (entry: ClipboardEntry) => Promise<string>;
}

/** The Markdown of each entry, in order, skipping entries that are gone or that give nothing. */
export async function gatherClips(entryIds: readonly string[], requests: GatherRequests): Promise<GatheredClips> {
  const parts: string[] = [];
  let hasImage = false;
  for (const entryId of entryIds) {
    const entry = await requests.entry(entryId);
    if (!entry) continue;
    const markdown = await requests.toMarkdown(entry);
    if (!markdown) continue;
    hasImage ||= entry.kind === "image";
    parts.push(markdown);
  }
  return { parts, hasImage };
}

/**
 * The text to put at the caret. An image, and a gathering of several, start a
 * line of their own rather than running on from what is already written.
 */
export function textToInsert({ parts, hasImage }: GatheredClips, caretMidLine: boolean): string {
  const markdown = parts.join("\n\n");
  const ownLine = (hasImage || parts.length > 1) && caretMidLine;
  return ownLine ? `\n${markdown}` : markdown;
}
