import { describe, expect, it } from "vitest";

import type { ClipboardSummary } from "../captureApi";
import { reuseUnchanged } from "./reuseUnchanged";

const entry = (id: string, over: Partial<ClipboardSummary> = {}): ClipboardSummary => ({
  id, kind: "text", preview: id, characters: 1, rich: false, sourceName: null, copiedAt: 1, pinned: false, ...over,
});

describe("reuseUnchanged", () => {
  it("keeps the earlier object for an entry that is equal, and the new one for an entry that changed", () => {
    const a = entry("a");
    const b = entry("b");
    const next = reuseUnchanged([a, b], [entry("a"), entry("b", { pinned: true })]);
    expect(next[0]).toBe(a);
    expect(next[1]).not.toBe(b);
    expect(next[1].pinned).toBe(true);
  });

  it("takes the new list's order and members", () => {
    const a = entry("a");
    const added = entry("n");
    const next = reuseUnchanged([a], [added, entry("a")]);
    expect(next).toEqual([added, a]);
    expect(next[0]).toBe(added);
    expect(next[1]).toBe(a);
  });

  it("notices each field that can change", () => {
    const base = entry("a");
    const changes: Partial<ClipboardSummary>[] = [{ kind: "link" }, { preview: "x" }, { characters: 9 }, { rich: true }, { sourceName: "Safari" }, { copiedAt: 2 }, { pinned: true }];
    for (const change of changes) expect(reuseUnchanged([base], [entry("a", change)])[0]).not.toBe(base);
  });
});
