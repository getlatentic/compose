import { describe, expect, it } from "vitest";
import type { WorkspaceCommentThread } from "../../features/comments/commentModel";
import { commentChanges, hasChanges, withChanges } from "./commentChanges";

const comment = (id: string, body = id) => ({ id, body }) as WorkspaceCommentThread;

describe("commentChanges", () => {
  it("finds what was added, changed and removed", () => {
    const [kept, edited, gone] = [comment("kept"), comment("edited"), comment("gone")];
    const after = [kept, comment("edited", "other words"), comment("new")];
    expect(commentChanges([kept, edited, gone], after)).toEqual({ changed: [after[1], after[2]], removed: ["gone"] });
  });

  it("finds nothing in an equal list", () => {
    expect(hasChanges(commentChanges([comment("a")], [comment("a")]))).toBe(false);
  });
});

describe("withChanges", () => {
  it("leaves the comments another window added", () => {
    const changes = commentChanges([comment("a"), comment("b")], [comment("a", "mine")]);
    const stored = [comment("a"), comment("b"), comment("theirs")];
    expect(withChanges(stored, changes)).toEqual([comment("a", "mine"), comment("theirs")]);
  });

  it("adds each new comment once", () => {
    const changes = commentChanges([], [comment("a", "mine")]);
    expect(withChanges([comment("a")], changes)).toEqual([comment("a", "mine")]);
  });
});
