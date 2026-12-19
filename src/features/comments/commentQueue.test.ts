import { describe, expect, it } from "vitest";

import type { WorkspaceCommentThread } from "./commentModel";
import { partitionComments, pruneSelection, toggleId } from "./commentQueue";

const thread = (id: string, status: "open" | "resolved") => ({ id, status }) as WorkspaceCommentThread;

describe("partitionComments", () => {
  it("splits open from resolved and keeps each side in order", () => {
    const { open, resolved } = partitionComments([thread("a", "open"), thread("b", "resolved"), thread("c", "open")]);
    expect(open.map((c) => c.id)).toEqual(["a", "c"]);
    expect(resolved.map((c) => c.id)).toEqual(["b"]);
  });

  it("returns two empty lists for no comments", () => {
    expect(partitionComments([])).toEqual({ open: [], resolved: [] });
  });
});

describe("pruneSelection", () => {
  const open = [thread("a", "open"), thread("b", "open")];

  it("drops ids that are no longer open", () => {
    expect([...pruneSelection(new Set(["a", "gone"]), open)]).toEqual(["a"]);
  });

  it("returns the very same set when nothing is dropped", () => {
    const selected = new Set(["a", "b"]);
    expect(pruneSelection(selected, open)).toBe(selected);
  });
});

describe("toggleId", () => {
  it("adds an id that is out and removes one that is in, without touching the input", () => {
    const empty = new Set<string>();
    const one = toggleId(empty, "a");
    expect([...one]).toEqual(["a"]);
    expect(empty.size).toBe(0);
    expect(toggleId(one, "a").size).toBe(0);
  });
});
