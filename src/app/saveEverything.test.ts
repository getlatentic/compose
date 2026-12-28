import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("../lib/ipc/liveNotesClient", async () => (await import("../testing/appForTests")).liveNotesClient);

import { registerActiveEditorFlush } from "../lib/editor/editorFlush";
import { app } from "../testing/appForTests";
import { openWorkspaces, typeIn } from "../testing/openNotesForTests";
import { saveEverything } from "./saveEverything";

beforeEach(async () => {
  app.reset();
  await openWorkspaces({ files: { "a.md": "alpha", "b.md": "beta" } }, { id: "other", files: { "c.md": "gamma" } });
  vi.useFakeTimers();
});
afterEach(() => {
  registerActiveEditorFlush(null);
  vi.useRealTimers();
});

it("saves the notes of every workspace", async () => {
  typeIn("b.md", "typed ");
  typeIn("c.md", "typed ", "other");
  await saveEverything();
  expect(app.saves).toEqual([["ws/b.md", "typed beta"], ["other/c.md", "typed gamma"]]);
});

it("saves what is typed while the disk is slow", async () => {
  typeIn("a.md", "one ");
  app.writing = new Promise((resolve) => setTimeout(resolve, 1000));
  const saved = saveEverything();
  registerActiveEditorFlush(() => {
    registerActiveEditorFlush(null);
    typeIn("a.md", "two ");
  });
  await vi.advanceTimersByTimeAsync(3000);
  await saved;
  expect(app.files.get("ws/a.md")).toBe("two one alpha");
});

it("a save that never ends does not hold up leaving", async () => {
  typeIn("a.md", "one ");
  app.writing = new Promise(() => {});
  const left = vi.fn();
  void saveEverything().then(left);
  await vi.advanceTimersByTimeAsync(3000);
  expect(left).toHaveBeenCalledOnce();
});
