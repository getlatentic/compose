import type { ClipboardSummary } from "../captureApi";

const same = (one: ClipboardSummary, other: ClipboardSummary): boolean =>
  one.id === other.id &&
  one.kind === other.kind &&
  one.preview === other.preview &&
  one.characters === other.characters &&
  one.rich === other.rich &&
  one.sourceName === other.sourceName &&
  one.copiedAt === other.copiedAt &&
  one.pinned === other.pinned;

/** `next`, with each entry the very object from `previous` when nothing about it changed, so rows can tell. */
export function reuseUnchanged(previous: readonly ClipboardSummary[], next: readonly ClipboardSummary[]): ClipboardSummary[] {
  const before = new Map(previous.map((item) => [item.id, item]));
  return next.map((item) => {
    const old = before.get(item.id);
    return old && same(old, item) ? old : item;
  });
}
