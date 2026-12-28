// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

const files = vi.hoisted(() => ({ createFile: vi.fn(), renameFile: vi.fn(), moveFolder: vi.fn(), deleteFile: vi.fn(), deleteFolder: vi.fn() }));
vi.mock("../../lib/ipc/liveNotesClient", async () => (await import("../../testing/appForTests")).liveNotesClient);
vi.mock("../../lib/ipc/filesClient", async (importOriginal) => ({ ...(await importOriginal<object>()), ...files }));
vi.mock("../../lib/ipc/workspaceClient", async (importOriginal) => ({ ...(await importOriginal<object>()), saveWorkspaceTabs: vi.fn(async () => {}) }));
vi.mock("../../lib/runtime/desktopRuntime", () => ({ isTauriRuntime: () => true }));

import { app, fileCommands } from "../../testing/appForTests";
import { openWorkspaces, store, typeIn, workspace as ws } from "../../testing/openNotesForTests";
import { useWorkspaceStore } from "../workspaceStore";

const setUp = (paths: string[], folders: string[] = []) =>
  openWorkspaces({ files: Object.fromEntries(paths.map((path) => [path, `${path} text`])), folders });

beforeEach(() => {
  app.reset();
  for (const [name, mock] of Object.entries(files)) mock.mockReset().mockImplementation(fileCommands[name as keyof typeof files]);
});

describe("renaming a file by its path", () => {
  it("renames the file it is given and leaves the open note alone", async () => {
    await setUp(["a.md", "b.md"]);
    await store().renameFile("b.md", "c.md");
    expect(files.renameFile).toHaveBeenCalledWith("ws", "b.md", "c.md");
    expect(ws().activeFilePath).toBe("a.md");
    expect(ws().files.map((entry) => entry.relativePath)).toEqual(["a.md", "c.md"]);
    expect(ws().fileContents["c.md"]?.content).toBe("b.md text");
    expect(app.open.sort()).toEqual(["ws/a.md", "ws/c.md"]);
  });

  it("renames the open note through renameActiveFile", async () => {
    await setUp(["a.md", "b.md"]);
    await store().renameActiveFile("z.md");
    expect(files.renameFile).toHaveBeenCalledWith("ws", "a.md", "z.md");
    expect(ws().activeFilePath).toBe("z.md");
    expect(ws().fileContents["z.md"]?.content).toBe("a.md text");
  });

  it("points Back and Forward at the new name", async () => {
    await setUp(["a.md", "b.md"]);
    useWorkspaceStore.setState({
      navHistory: [
        { kind: "file", id: "b.md", workspaceId: "ws" },
        { kind: "file", id: "a.md", workspaceId: "ws" },
      ],
      navIndex: 1,
    });
    await store().renameFile("b.md", "c.md");
    expect(store().navHistory.map((entry) => entry.id)).toEqual(["c.md", "a.md"]);
    expect(store().navIndex).toBe(1);
  });
});

describe("deleting a folder", () => {
  it("saves the unsaved notes inside it before they go to the trash, and no others", async () => {
    await setUp(["Talks/x.md", "Talks/y.md", "other.md"], ["Talks"]);
    typeIn("Talks/x.md", "typed ");
    typeIn("other.md", "typed ");
    let savedBefore = 0;
    files.deleteFolder.mockImplementationOnce(async () => {
      savedBefore = app.saves.length;
      return null;
    });
    await store().deleteFolder("Talks");
    expect(app.saves).toEqual([["ws/Talks/x.md", "typed Talks/x.md text"]]);
    expect(savedBefore).toBe(1);
    expect(ws().files.map((entry) => entry.relativePath)).toEqual(["other.md"]);
  });
});

describe("where a new note goes", () => {
  it("goes in the folder chosen in the tree", async () => {
    await setUp(["a.md"], ["Ideas"]);
    store().setNewNoteDir("Ideas");
    await store().createNote();
    expect(files.createFile.mock.calls[0]).toEqual(["ws", "Ideas/untitled-1.md", expect.any(String)]);
  });

  it("goes to the top level once the chosen folder is gone", async () => {
    await setUp(["a.md"], ["Ideas"]);
    store().setNewNoteDir("Gone");
    await store().createNote();
    expect(files.createFile.mock.calls[0]).toEqual(["ws", "untitled-1.md", expect.any(String)]);
  });
});
