// @vitest-environment jsdom
import { act, render } from "@testing-library/react";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const files = vi.hoisted(() => ({ createFile: vi.fn(), renameFile: vi.fn(), moveFolder: vi.fn(), deleteFile: vi.fn(), deleteFolder: vi.fn() }));
vi.mock("../../lib/ipc/liveNotesClient", async () => (await import("../../testing/appForTests")).liveNotesClient);
vi.mock("../../lib/ipc/filesClient", async (importOriginal) => ({ ...(await importOriginal<object>()), ...files }));
vi.mock("../../lib/ipc/workspaceClient", async (importOriginal) => ({ ...(await importOriginal<object>()), saveWorkspaceTabs: vi.fn(async () => {}) }));
vi.mock("../../lib/runtime/desktopRuntime", () => ({ isTauriRuntime: () => true }));

import { app, fileCommands } from "../../testing/appForTests";
import { bufferOf, held, openWorkspaces, settled, ShownNote, store, stubLayout, typeIn, typeInEditor, workspace } from "../../testing/openNotesForTests";

beforeAll(stubLayout);
beforeEach(async () => {
  app.reset();
  for (const [name, mock] of Object.entries(files)) mock.mockReset().mockImplementation(fileCommands[name as keyof typeof files]);
  await openWorkspaces({ files: { "a.md": "alpha\n", "b.md": "beta\n" } }, { id: "other", files: { "a.md": "other\n" } });
});

const listed = () => workspace().files.map((entry) => entry.relativePath);
const heard = (kind: "created" | "removed", relativePath: string) =>
  store().handleFsEvent("ws", kind === "created" ? { kind, relativePath, lastModifiedMs: 80, isDir: false } : { kind, relativePath, lastModifiedMs: null });

describe("typing just before the note leaves the editor", () => {
  const other = () => [{ id: "other", name: "other", path: "/tmp/other", openFiles: ["a.md"], activeFile: "a.md" }];
  const hydrate = (records: object[]) =>
    store().hydrateWorkspaces({ activeWorkspaceId: "other", shownWorkspaceIds: ["other"], onboarding: store().onboarding, workspaces: records as never });

  it.each([
    ["another tab is selected", () => store().selectFile("b.md")],
    ["a new note takes the editor", () => store().createNote()],
    ["another workspace is chosen", () => store().switchWorkspace("other")],
    ["a folder is opened", () => hydrate([{ id: "ws", name: "ws", path: "/tmp/ws", openFiles: ["a.md"], activeFile: "a.md" }, ...other()])],
    ["its tab closes", () => store().closeFileTab("a.md")],
    ["its workspace is removed", () => hydrate(other())],
  ])("stays in its note when %s", async (_, leave) => {
    const { container } = render(<ShownNote />);
    typeInEditor(container, "typed ");
    await act(async () => void (await leave()));
    await settled();
    await app.autosave();
    expect(app.saves).toEqual([["ws/a.md", "typed alpha\n"]]);
    expect(app.files.get("ws/b.md")).toBe("beta\n");
    expect(app.files.get("other/a.md")).toBe("other\n");
  });

  it("is dropped with a note the user discarded", async () => {
    typeIn("a.md", "typed ");
    await settled();
    bufferOf("a.md").note!.discard();
    act(() => store().closeFileTab("a.md"));
    await settled();
    await app.autosave();
    expect(app.saves).toEqual([]);
    expect(app.open).not.toContain("ws/a.md");
  });
});

it("a tab closed and opened again shows what was typed", async () => {
  typeIn("a.md", "typed ");
  act(() => store().closeFileTab("a.md"));
  await settled();
  await act(() => store().selectFile("a.md"));
  expect(bufferOf("a.md").content).toBe("typed alpha\n");
});

it("a note whose tab closed while it opened is closed again", async () => {
  act(() => store().closeFileTab("b.md"));
  await settled();
  const read = held();
  app.reading = read.promise;
  const opening = store().selectFile("b.md");
  act(() => store().closeFileTab("b.md"));
  await act(async () => {
    read.release();
    await opening;
  });
  expect(app.open).not.toContain("ws/b.md");
  expect(bufferOf("b.md")).toBeUndefined();
});

describe("typing while the note moves", () => {
  it("goes with a renamed note", async () => {
    const rename = held();
    files.renameFile.mockImplementationOnce(async (id: string, from: string, to: string) => {
      await rename.promise;
      await fileCommands.renameFile(id, from, to);
    });
    const { container } = render(<ShownNote />);
    typeInEditor(container, "early ");
    const renamed = store().renameActiveFile("c.md");
    await settled();
    typeInEditor(container, "late ");
    // The watcher may report it before it has ended.
    const event = heard("removed", "a.md");
    await settled();
    await act(async () => {
      rename.release();
      await Promise.all([renamed, event]);
    });
    await app.autosave();
    expect(workspace().activeFilePath).toBe("c.md");
    expect(bufferOf("a.md")).toBeUndefined();
    expect(bufferOf("c.md")).toMatchObject({ content: "late early alpha\n", dirty: false });
    expect(app.files.get("ws/c.md")).toBe("late early alpha\n");
    expect(app.files.has("ws/a.md")).toBe(false);
  });

  it("goes with a moved folder", async () => {
    await openWorkspaces({ files: { "f/x.md": "x\n" }, folders: ["f", "g"] });
    const move = held();
    files.moveFolder.mockImplementationOnce(async (id: string, from: string, to: string) => {
      await move.promise;
      return fileCommands.moveFolder(id, from, to);
    });
    const { container } = render(<ShownNote />);
    const moved = store().moveFolder("f", "g");
    await settled();
    typeInEditor(container, "late ");
    const event = heard("removed", "f");
    await settled();
    await act(async () => {
      move.release();
      await Promise.all([moved, event]);
    });
    await app.autosave();
    expect(bufferOf("g/f/x.md")).toMatchObject({ content: "late x\n", dirty: false });
    expect([...app.files.keys()].filter((key) => key.startsWith("ws/")).sort()).toEqual(["ws/a.md", "ws/b.md", "ws/g/f/x.md"]);
  });
});

describe("what the watcher reports of files in motion", () => {
  it("lists a renamed note once when its new name is reported first", async () => {
    const rename = held();
    files.renameFile.mockReturnValueOnce(rename.promise);
    const renamed = store().renameActiveFile("c.md");
    await settled();
    const event = heard("created", "c.md");
    await settled();
    await act(async () => {
      rename.release();
      await Promise.all([renamed, event]);
    });
    expect(listed()).toEqual(["b.md", "c.md"]);
  });

  it("keeps a note another program deletes and writes again during a save", async () => {
    typeIn("a.md", "typed ");
    const write = held();
    app.writing = write.promise;
    const removed = heard("removed", "a.md");
    const created = heard("created", "a.md");
    await act(async () => {
      write.release();
      await Promise.all([removed, created]);
    });
    expect(listed()).toEqual(["a.md", "b.md"]);
  });

  it("deletes a folder after the save of its closed note", async () => {
    await openWorkspaces({ files: { "f/x.md": "x\n" }, folders: ["f"] });
    typeIn("f/x.md", "typed ");
    const write = held();
    app.writing = write.promise;
    act(() => store().closeFileTab("f/x.md"));
    const deleted = store().deleteFolder("f");
    await act(async () => {
      write.release();
      await deleted;
    });
    await settled();
    expect(app.files.has("ws/f/x.md")).toBe(false);
  });
});

it("two new notes asked for at once get two names", async () => {
  await act(() => Promise.all([store().createNote(), store().createNote()]));
  expect(files.createFile.mock.calls.map((call) => call[1])).toEqual(["untitled-1.md", "untitled-2.md"]);
});
