import { describe, expect, it, vi } from "vitest";

import type { ClipboardEntry, ClipboardSummary, QuickNote } from "./captureApi";
import { gatherClips, inCopyOrder, neighbourNoteId, newNoteIntent, pinRequest, textToInsert } from "./quickNoteModel";

const summary = (id: string, copiedAt: number, pinned = false) =>
  ({ id, kind: "text", preview: id, characters: 1, rich: false, sourceName: null, copiedAt, pinned }) as ClipboardSummary;
const entry = (id: string, kind: ClipboardEntry["kind"] = "text") => ({ id, kind, text: id, html: null, imageDataUrl: null }) as ClipboardEntry;

describe("inCopyOrder", () => {
  it("puts the picked copies oldest first, whatever order they were picked or listed in", () => {
    const items = [summary("new", 30), summary("old", 10), summary("mid", 20)];
    expect(inCopyOrder(items, ["new", "old", "mid"])).toEqual(["old", "mid", "new"]);
  });

  it("leaves out what is not picked and what is not listed", () => {
    expect(inCopyOrder([summary("a", 1), summary("b", 2)], ["b", "ghost"])).toEqual(["b"]);
  });

  it("does not reorder the list it is given", () => {
    const items = [summary("b", 2), summary("a", 1)];
    inCopyOrder(items, ["a", "b"]);
    expect(items.map((item) => item.id)).toEqual(["b", "a"]);
  });
});

describe("pinRequest", () => {
  const items = [summary("a", 1, true), summary("b", 2, false)];

  it("pins the lot when any is unpinned", () => {
    expect(pinRequest(items, ["a", "b"])).toEqual({ ids: ["a", "b"], pinned: true });
  });

  it("unpins the lot when all are pinned", () => {
    expect(pinRequest(items, ["a"])).toEqual({ ids: ["a"], pinned: false });
  });

  it("asks nothing when nothing is picked", () => {
    expect(pinRequest(items, [])).toBeNull();
  });
});

describe("neighbourNoteId", () => {
  const notes = ["a", "b", "c"].map((id) => ({ id }) as QuickNote);

  it("steps within the list and stops at its ends", () => {
    expect(neighbourNoteId(notes, "b", 1)).toBe("c");
    expect(neighbourNoteId(notes, "b", -1)).toBe("a");
    expect(neighbourNoteId(notes, "c", 1)).toBeNull();
    expect(neighbourNoteId(notes, "a", -1)).toBeNull();
  });
});

describe("newNoteIntent", () => {
  it("is a blank note in the notes, and the picked copies in the clipboard", () => {
    expect(newNoteIntent("notes", 0)).toBe("blank");
    expect(newNoteIntent("clipboard", 2)).toBe("fromClips");
    expect(newNoteIntent("clipboard", 0)).toBeNull();
  });
});

describe("gatherClips", () => {
  it("skips entries that are gone or give no Markdown, and notes an image", async () => {
    const entries: Record<string, ClipboardEntry | null> = { a: entry("a"), gone: null, blank: entry("blank"), pic: entry("pic", "image") };
    const toMarkdown = vi.fn(async (e: ClipboardEntry) => (e.id === "blank" ? "" : `md:${e.id}`));
    const gathered = await gatherClips(["a", "gone", "blank", "pic"], { entry: async (id) => entries[id], toMarkdown });
    expect(gathered).toEqual({ parts: ["md:a", "md:pic"], hasImage: true });
  });

  it("does not count an image that gave no Markdown", async () => {
    const gathered = await gatherClips(["pic"], { entry: async () => entry("pic", "image"), toMarkdown: async () => "" });
    expect(gathered).toEqual({ parts: [], hasImage: false });
  });
});

describe("textToInsert", () => {
  it("runs a single text on from the caret", () => {
    expect(textToInsert({ parts: ["one"], hasImage: false }, true)).toBe("one");
  });

  it("starts an image on its own line when the caret is mid-line", () => {
    expect(textToInsert({ parts: ["![](x)"], hasImage: true }, true)).toBe("\n![](x)");
  });

  it("starts several on their own line, separated by a blank line", () => {
    expect(textToInsert({ parts: ["a", "b"], hasImage: false }, true)).toBe("\na\n\nb");
  });

  it("adds no line break when the caret is at the start of a line", () => {
    expect(textToInsert({ parts: ["a", "b"], hasImage: true }, false)).toBe("a\n\nb");
  });
});
