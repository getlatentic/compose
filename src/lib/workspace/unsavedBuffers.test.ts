import { expect, it } from "vitest";

import type { WorkspaceFileBuffer } from "../../app/workspace/types";
import type { OpenNote } from "../documents/openNote";
import { stuckBuffers } from "./unsavedBuffers";

const buffer = (isStuck: boolean): WorkspaceFileBuffer => ({ conflict: false, content: "", dirty: true, note: { isStuck } as OpenNote });

it("finds the files whose text cannot be saved, among those whose text can or has no typing", () => {
  const stuck = buffer(true);
  const painted: WorkspaceFileBuffer = { conflict: false, content: "", dirty: false, painted: "" };
  const typedIn = { ...painted, content: "typed", dirty: true };
  expect(stuckBuffers({ fileContents: { "a.md": buffer(false), "b.md": stuck, "c.md": painted, "d.md": typedIn } })).toEqual([stuck, typedIn]);
  expect(stuckBuffers({ fileContents: {} })).toEqual([]);
});
