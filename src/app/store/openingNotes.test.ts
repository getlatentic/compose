// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

const files = vi.hoisted(() => ({ createFile: vi.fn(), renameFile: vi.fn(), moveFolder: vi.fn(), deleteFile: vi.fn(), deleteFolder: vi.fn() }));
vi.mock("../../lib/ipc/liveNotesClient", async () => (await import("../../testing/appForTests")).liveNotesClient);
vi.mock("../../lib/ipc/filesClient", async (importOriginal) => ({ ...(await importOriginal<object>()), ...files }));

import { useToastStore } from "../../features/toast/toastStore";
import type { OpenNote } from "../../lib/documents/openNote";
import { app, fileCommands } from "../../testing/appForTests";
import { bufferOf, held, openWorkspaces, settled, store, workspace } from "../../testing/openNotesForTests";
import { applyPaintedFile } from "../workspace/files";
import { useWorkspaceStore } from "../workspaceStore";
import { carryTyping } from "./openNotes";

const toasts = () => useToastStore.getState().toasts.map(({ message }) => message);

beforeEach(() => {
  app.reset();
  useToastStore.setState({ toasts: [] });
  for (const [name, mock] of Object.entries(files)) mock.mockReset().mockImplementation(fileCommands[name as keyof typeof files]);
});

describe("opening a note", () => {
  beforeEach(() => openWorkspaces({ files: { "notes/a.md": "# Hello", "b.md": "b" }, open: [] }));

  it("opens its tab, activates it and has its text", async () => {
    await store().selectFile("notes/a.md");
    expect(workspace()).toMatchObject({ activeFilePath: "notes/a.md", openFilePaths: ["notes/a.md"] });
    expect(bufferOf("notes/a.md")).toMatchObject({ content: "# Hello", dirty: false, conflict: false });
  });

  it("opens it once, however often it is asked for", async () => {
    await Promise.all([store().selectFile("b.md"), store().ensureActiveBuffer()]);
    await store().selectFile("b.md");
    await store().ensureActiveBuffer();
    expect(app.openings).toEqual(["ws/b.md"]);
  });

  it("keeps the tab, and says why, when the file cannot be read now", async () => {
    app.readError = new Error("disk gone");
    await store().selectFile("b.md");
    expect(toasts()).toEqual(["disk gone"]);
    expect(workspace().openFilePaths).toEqual(["b.md"]);
    app.readError = null;
    await store().ensureActiveBuffer();
    expect(bufferOf("b.md").content).toBe("b");
  });

  it("closes the tab of a file that is gone, without a word", async () => {
    await store().selectFile("ghost.md");
    expect(workspace().openFilePaths).toEqual([]);
    expect(toasts()).toEqual([]);
  });
});

describe("typing in the text a launch painted", () => {
  const PAINTED = "---\nstatus: draft\n---\none\ntwo\nthree\n";

  beforeEach(async () => {
    await openWorkspaces({ files: { "a.md": PAINTED }, open: [] });
    const open = { ...workspace(), openFilePaths: ["a.md"], activeFilePath: "a.md" };
    useWorkspaceStore.setState({ workspaces: [applyPaintedFile(open, "a.md", PAINTED)] });
  });

  it("goes in the note when it opens, next to what changed in the file meanwhile", async () => {
    const read = held();
    app.reading = read.promise;
    const opening = store().ensureActiveBuffer();
    store().typeInPaintedFile("ws", "a.md", PAINTED.replace("two", "two typed"));
    expect(bufferOf("a.md").dirty).toBe(true);
    app.files.set("ws/a.md", PAINTED.replace("one", "one changed"));
    read.release();
    await opening;
    await settled();
    await app.autosave();
    const both = "---\nstatus: draft\n---\none changed\ntwo typed\nthree\n";
    expect(bufferOf("a.md")).toMatchObject({ content: both, dirty: false });
    expect(app.files.get("ws/a.md")).toBe(both);
  });

  it("is kept when the note cannot be opened, and saved once it can", async () => {
    store().typeInPaintedFile("ws", "a.md", PAINTED.replace("two", "two typed"));
    app.readError = new Error("disk gone");
    await store().ensureActiveBuffer();
    expect(bufferOf("a.md")).toMatchObject({ dirty: true, content: expect.stringContaining("two typed") });
    app.readError = null;
    await store().saveAllDirtyBuffers();
    expect(app.files.get("ws/a.md")).toContain("two typed");
  });

  it("is in the note once a save that came while it opened has ended", async () => {
    const read = held();
    app.reading = read.promise;
    const opening = store().ensureActiveBuffer();
    store().typeInPaintedFile("ws", "a.md", PAINTED.replace("two", "two typed"));
    let hasSaved = false;
    const saving = store().saveActiveFile().then(() => (hasSaved = true));
    await settled();
    expect(hasSaved).toBe(false);
    read.release();
    await Promise.all([opening, saving]);
    expect(app.files.get("ws/a.md")).toContain("two typed");
    expect(app.openings).toEqual(["ws/a.md"]);
  });

  it("goes in a plain-text file as it was typed, whatever it starts with", async () => {
    await openWorkspaces({ files: { "a.txt": PAINTED }, open: [] });
    const open = { ...workspace(), openFilePaths: ["a.txt"], activeFilePath: "a.txt" };
    useWorkspaceStore.setState({ workspaces: [applyPaintedFile(open, "a.txt", PAINTED)] });
    const typed = PAINTED.replace("draft", "done").replace("two", "2");
    store().typeInPaintedFile("ws", "a.txt", typed);
    await store().saveAllDirtyBuffers();
    expect(app.files.get("ws/a.txt")).toBe(typed);
  });

  it("goes in a plain-text file that starts with a byte order mark", async () => {
    const note = { document: { head: "\uFEFF", body: PAINTED }, takeTyping: vi.fn() };
    const buffer = { painted: `\uFEFF${PAINTED}`, content: `\uFEFF${PAINTED.replace("draft", "done")}`, conflict: false, dirty: true };
    carryTyping(note as unknown as OpenNote, "a.txt", buffer);
    expect(note.takeTyping).toHaveBeenCalledWith(PAINTED, PAINTED.replace("draft", "done"));
  });

  it("changes nothing when there was none", async () => {
    await store().ensureActiveBuffer();
    await app.autosave();
    expect(app.saves).toEqual([]);
  });
});

describe("the note's properties", () => {
  it("change in the front matter, and nothing else in the file", async () => {
    await openWorkspaces({ files: { "a.md": "---\nstatus: draft\n---\n\n# Hello\n" } });
    await store().setActiveProperties({ status: "done" });
    await settled();
    await app.autosave();
    expect(app.files.get("ws/a.md")).toBe("---\nstatus: done\n---\n\n# Hello\n");
  });
});

describe("the chat's context", () => {
it("switching tabs leaves the chat context where the user pinned it", async () => {
  await openWorkspaces({ files: { "a.md": "a", "b.md": "b" }, open: [] });
  await store().selectFile("a.md");
  store().addChatFileContext({ label: "a.md", path: "a.md" });

  await store().selectFile("b.md");

  const ws = workspace();
  expect(ws?.activeFilePath).toBe("b.md");
  expect(ws?.chatThread.contextItems.map((item) => item.path)).toEqual(["a.md"]);
});

it("a new chat defaults its context to the active file", async () => {
  await openWorkspaces({ files: { "a.md": "a", "b.md": "b" }, open: [] });
  await store().selectFile("a.md");
  store().addChatFileContext({ label: "a.md", path: "a.md" });
  await store().selectFile("b.md");

  await store().newChat();

  const ctx = workspace()?.chatThread.contextItems;
  expect(ctx?.map((item) => item.path)).toEqual(["b.md"]);
});

it("deleting a file removes only its context item, keeping the rest", async () => {
  await openWorkspaces({ files: { "a.md": "a", "b.md": "b" }, open: [] });
  await store().selectFile("a.md");
  await store().selectFile("b.md");
  store().addChatFileContext({ label: "a.md", path: "a.md" });
  store().addChatFileContext({ label: "b.md", path: "b.md" });

  await store().deleteActiveFile(); // active is b.md

  const ctx = workspace()?.chatThread.contextItems;
  expect(ctx?.map((item) => item.path)).toEqual(["a.md"]);
});

it("renaming a context file re-points its context item to the new path", async () => {
  await openWorkspaces({ files: { "a.md": "a", "b.md": "b" }, open: [] });
  await store().selectFile("a.md");
  store().addChatFileContext({ label: "a.md", path: "a.md" });

  await store().renameActiveFile("c.md");

  const ctx = workspace()?.chatThread.contextItems;
  expect(ctx?.map((item) => item.path)).toEqual(["c.md"]);
});

it("moving a file = renaming it into another folder, carrying its open tab", async () => {
  await openWorkspaces({ files: { "a.md": "a", "b.md": "b" }, open: [] });
  await store().selectFile("a.md");

  await store().renameActiveFile("Archive/a.md");

  const ws = workspace();
  expect(ws?.activeFilePath).toBe("Archive/a.md");
  expect(ws?.openFilePaths).toContain("Archive/a.md");
  expect(ws?.openFilePaths).not.toContain("a.md");
});
});
