import type { ClipboardSummary } from "../captureApi";
import { timeAgo } from "../timeAgo";

/** What the list says an entry is: its text, its link, or its files' names. */
export function clipText(item: ClipboardSummary): string {
  if (item.kind === "image") return "Image";
  if (item.kind === "files") {
    const names = item.preview.split("\n").filter(Boolean).map((path) => path.slice(path.lastIndexOf("/") + 1));
    return names.join(", ");
  }
  return item.preview.trim();
}

/** The line under an entry: where it came from, how long ago, and whether it is pinned. */
export function clipMeta(item: ClipboardSummary, now = Date.now()): string {
  return [item.sourceName, timeAgo(item.copiedAt, now), item.pinned ? "Pinned" : null].filter(Boolean).join(" · ");
}
