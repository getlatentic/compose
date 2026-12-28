import { expect, it } from "vitest";

import type { WorkspaceFileBuffer } from "../../app/workspace/types";
import type { OpenNote } from "../documents/openNote";
import { stuckNotes } from "./unsavedBuffers";

const buffer = (isStuck: boolean): WorkspaceFileBuffer => ({ conflict: false, content: "", dirty: true, note: { isStuck } as OpenNote });

it("finds the notes that cannot be saved, among those that can and a text without a note", () => {
  const stuck = buffer(true);
  const painted: WorkspaceFileBuffer = { conflict: false, content: "", dirty: false, painted: "" };
  expect(stuckNotes({ fileContents: { "a.md": buffer(false), "b.md": stuck, "c.md": painted } })).toEqual([stuck.note]);
  expect(stuckNotes({ fileContents: {} })).toEqual([]);
});
