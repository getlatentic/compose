// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

import { app } from "../../testing/appForTests";
import { settled } from "../../testing/openNotesForTests";
import type { LiveNote } from "../ipc/liveNotesClient";
import { OpenNote } from "./openNote";

beforeEach(() => app.reset({ "/n.md": "one" }));

const openLive = (): Promise<LiveNote> => app.openNote({ kind: "external", path: "/n.md" });

describe("typing that does not reach the app", () => {
  it("is said to be stuck, and closing says it is lost", async () => {
    const live = await openLive();
    const onError = vi.fn();
    const push = vi.fn(() => Promise.reject(new Error("no answer")));
    const note = new OpenNote({ ...live, push }, vi.fn(), onError);
    expect(note.isStuck).toBe(false);
    note.document.edit({ from: 3, insert: " typed" });
    await settled();
    expect(onError).toHaveBeenCalled();
    expect(note.isStuck).toBe(true);
    expect(await note.close()).toContain("did not reach the app");
  });

  it("is not stuck once a later try gets there", async () => {
    const live = await openLive();
    const push = vi.fn(live.push).mockRejectedValueOnce(new Error("no answer"));
    const note = new OpenNote({ ...live, push }, vi.fn(), vi.fn());
    note.document.edit({ from: 3, insert: " typed" });
    await settled();
    await note.save();
    expect(note.isStuck).toBe(false);
    // Closing right after typing asks nothing: it is on its way.
    note.document.edit({ from: 0, insert: "just " });
    expect(note.isStuck).toBe(false);
    expect(await note.close()).toBeNull();
    expect(app.files.get("/n.md")).toBe("just one typed");
  });
});

it("puts what was typed before it came at its place in a text changed above and below", async () => {
  app.files.set("/t.md", "TOP\nmiddle\nBOTTOM");
  const note = new OpenNote(await app.openNote({ kind: "external", path: "/t.md" }), vi.fn(), vi.fn());
  note.takeTyping("top\nmiddle\nbottom", "top\nmiddle typed\nbottom");
  expect(note.content).toBe("TOP\nmiddle typed\nBOTTOM");
});

it("has one kind of line break in its text, and edits it at the place in that text", async () => {
  app.files.set("/w.md", "---\r\nk: 1\r\n---\r\none two\n");
  const note = new OpenNote(await app.openNote({ kind: "external", path: "/w.md" }), vi.fn(), vi.fn());
  expect(note.content).toBe("---\nk: 1\n---\none two\n");
  const from = note.content.indexOf("two");
  note.replace({ from, to: from + 3, insert: "2" });
  expect(note.content).toBe("---\nk: 1\n---\none 2\n");
});
