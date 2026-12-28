import { ChangeSet } from "@codemirror/state";
import { beforeEach, expect, it } from "vitest";

import { openPreviewNote } from "./previewNotes";
import { _resetVirtualWorkspaceForTests, vwCreate, vwRead } from "./virtualWorkspace";

beforeEach(() => _resetVirtualWorkspaceForTests());

it("keeps what is typed, and the front matter as it was written", async () => {
  await vwCreate("w", "a.md", "---\ntags:   [x]\n---\n\nHello\n");
  const note = await openPreviewNote("w", "a.md");
  const edit = ChangeSet.of({ from: note.start.body.indexOf("Hello") + 5, insert: " Bọ́lá" }, note.start.body.length);
  expect(await note.push(0, [edit.toJSON()])).toEqual({ kind: "taken", version: 1 });
  expect((await vwRead("w", "a.md")).content).toBe("---\ntags:   [x]\n---\n\nHello Bọ́lá\n");
});

it("takes a new front matter", async () => {
  await vwCreate("w", "a.md", "Hello\n");
  const note = await openPreviewNote("w", "a.md");
  await note.setHead("---\na: 1\n---\n");
  expect((await vwRead("w", "a.md")).content).toBe("---\na: 1\n---\nHello\n");
});
