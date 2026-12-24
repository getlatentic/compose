import { describe, expect, it } from "vitest";

import type { ClipboardSummary } from "../captureApi";
import { clipMeta, clipText } from "./clipText";

const NOW = 1_700_000_000_000;
const summary = (over: Partial<ClipboardSummary>): ClipboardSummary => ({
  id: "a", kind: "text", preview: "", characters: 0, rich: false, sourceName: null, copiedAt: NOW, pinned: false, ...over,
});

describe("clipText", () => {
  it("shows a text entry trimmed", () => {
    expect(clipText(summary({ preview: "  hello \n" }))).toBe("hello");
  });

  it("shows a link as it is", () => {
    expect(clipText(summary({ kind: "link", preview: "https://x.io" }))).toBe("https://x.io");
  });

  it("names an image, since it has no text", () => {
    expect(clipText(summary({ kind: "image", preview: "ignored" }))).toBe("Image");
  });

  it("lists the file names, without their folders or blank lines", () => {
    expect(clipText(summary({ kind: "files", preview: "/a/b/one.md\n\n/two.md" }))).toBe("one.md, two.md");
  });
});

describe("clipMeta", () => {
  it("joins source, age and pin, leaving out what is missing", () => {
    const item = summary({ sourceName: "Safari", copiedAt: NOW - 3_600_000 * 2, pinned: true });
    expect(clipMeta(item, NOW)).toBe(`Safari · ${new Intl.RelativeTimeFormat(undefined, { numeric: "auto", style: "short" }).format(-2, "hour")} · Pinned`);
    expect(clipMeta(summary({}), NOW)).not.toContain("·");
  });
});
