// @vitest-environment jsdom
import { act, render } from "@testing-library/react";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const files = vi.hoisted(() => ({ createFile: vi.fn(), renameFile: vi.fn(), moveFolder: vi.fn(), deleteFile: vi.fn(), deleteFolder: vi.fn() }));
vi.mock("../../lib/ipc/liveNotesClient", async () => (await import("../../testing/appForTests")).liveNotesClient);
vi.mock("../../lib/ipc/filesClient", async (importOriginal) => ({ ...(await importOriginal<object>()), ...files }));
vi.mock("../../lib/ipc/workspaceClient", async (importOriginal) => ({ ...(await importOriginal<object>()), saveWorkspaceTabs: vi.fn(async () => {}) }));
vi.mock("../../lib/runtime/desktopRuntime", () => ({ isTauriRuntime: () => true }));

import { useToastStore } from "../../features/toast/toastStore";
import { app, fileCommands } from "../../testing/appForTests";
import { bufferOf, held, openWorkspaces, settled, ShownNote, store, stubLayout, typeInEditor, workspace } from "../../testing/openNotesForTests";
import { saveEverything } from "../saveEverything";
import { useWorkspaceStore } from "../workspaceStore";
import { startReviewRun } from "./reviewRun";

beforeAll(stubLayout);
beforeEach(async () => {
  app.reset();
  useToastStore.setState({ toasts: [] });
  for (const [name, mock] of Object.entries(files)) mock.mockReset().mockImplementation(fileCommands[name as keyof typeof files]);
  await openWorkspaces({ files: { "a.md": "alpha\n", "b.md": "beta\n" } });
});

const note = () => bufferOf("a.md");
const lastToast = () => useToastStore.getState().toasts.slice(-1)[0]?.message;
const removed = (path: string) => act(() => store().handleFsEvent("ws", { kind: "removed", relativePath: path, lastModifiedMs: null }));

describe("typing not saved yet, when the note changes on disk", () => {
  async function typeThenChange() {
    const { container } = render(<ShownNote />);
    typeInEditor(container, "typed ");
    await settled();
    act(() => app.changeOnDisk("ws/a.md", "other app\n"));
    return container;
  }

  it("is kept, and the user is asked", async () => {
    const container = await typeThenChange();
    expect(note()).toMatchObject({ content: "typed alpha\n", dirty: true, conflict: true });
    expect(container.textContent).toContain("typed alpha");
  });

  it("is not written over the file until the user answers, not even by saving", async () => {
    const container = await typeThenChange();
    typeInEditor(container, "more ");
    await act(() => app.autosave());
    await act(() => store().saveActiveFile());
    expect(app.saves).toEqual([]);
    expect(lastToast()).toContain("changed on disk");
    await act(() => store().resolveConflict("mine"));
    expect(app.saves).toEqual([["ws/a.md", "more typed alpha\n"]]);
    expect(note()).toMatchObject({ dirty: false, conflict: false });
  });

  it("goes when the user takes the other text", async () => {
    const container = await typeThenChange();
    await act(() => store().resolveConflict("theirs"));
    expect(note()).toMatchObject({ content: "other app\n", dirty: false, conflict: false });
    expect(container.textContent).toContain("other app");
    expect(app.saves).toEqual([]);
  });

  it("waits for the answer while another note is in front", async () => {
    await typeThenChange();
    await act(() => store().selectFile("b.md"));
    await act(() => saveEverything());
    expect(app.files.get("ws/a.md")).toBe("other app\n");
    expect(note()).toMatchObject({ content: "typed alpha\n", dirty: true, conflict: true });
  });

  it("goes in the deleted file when the user deletes the note", async () => {
    await typeThenChange();
    await act(() => store().deleteActiveFile());
    expect(app.saves).toEqual([["ws/a.md", "typed alpha\n"]]);
    expect(files.deleteFile).toHaveBeenCalledOnce();
  });
});

it("a change on disk shows at once in a note without unsaved typing", async () => {
  const { container } = render(<ShownNote />);
  act(() => app.changeOnDisk("ws/a.md", "assistant\n"));
  await settled();
  expect(container.textContent).toContain("assistant");
  act(() => note().note!.refresh());
  expect(note()).toMatchObject({ content: "assistant\n", dirty: false, conflict: false });
});

it("an assistant run first saves what is on screen, so the assistant reads it", async () => {
  const { container } = render(<ShownNote />);
  typeInEditor(container, "typed ");
  const { setState: set, getState: get } = useWorkspaceStore;
  await act(() => startReviewRun({ set, get, workspace: workspace(), runId: "run", plan: { folders: [], editGuard: "snapshot", landing: "inPlace" }, feedback: null }));
  expect(app.files.get("ws/a.md")).toBe("typed alpha\n");
  expect(note().dirty).toBe(false);
});

it("leaving saves what was typed a moment ago", async () => {
  const { container } = render(<ShownNote />);
  typeInEditor(container, "typed ");
  await act(() => saveEverything());
  expect(app.files.get("ws/a.md")).toBe("typed alpha\n");
});

it("typing goes on while a save fails, and the reason is told once", async () => {
  const { container } = render(<ShownNote />);
  app.saveError = "the disk is full";
  typeInEditor(container, "one ");
  await settled();
  await act(() => app.autosave());
  typeInEditor(container, "two ");
  await settled();
  await act(() => app.autosave());
  expect(useToastStore.getState().toasts.map(({ message }) => message)).toEqual([expect.stringContaining("the disk is full")]);
  app.saveError = null;
  await act(() => app.autosave());
  expect(app.files.get("ws/a.md")).toBe("two one alpha\n");
});

describe("a note another program deleted", () => {
  it("keeps its tab and its unsaved typing, and does not come back by itself", async () => {
    const { container } = render(<ShownNote />);
    typeInEditor(container, "typed ");
    app.deleteOnDisk("ws/a.md");
    await removed("a.md");
    await act(() => store().selectFile("b.md"));
    await act(() => saveEverything());
    expect(workspace().openFilePaths).toContain("a.md");
    expect(workspace().files.map((entry) => entry.relativePath)).toEqual(["b.md"]);
    expect(note()).toMatchObject({ content: "typed alpha\n", dirty: true });
    expect(app.files.has("ws/a.md")).toBe(false);
  });

  it("comes back when the user saves it", async () => {
    const { container } = render(<ShownNote />);
    typeInEditor(container, "typed ");
    app.deleteOnDisk("ws/a.md");
    await removed("a.md");
    await act(() => store().saveActiveFile());
    expect(app.files.get("ws/a.md")).toBe("typed alpha\n");
    expect(note().dirty).toBe(false);
  });

  it("closes its tab when it has nothing unsaved", async () => {
    app.deleteOnDisk("ws/a.md");
    await removed("a.md");
    await settled();
    expect(workspace().openFilePaths).toEqual(["b.md"]);
    expect(app.open).toEqual(["ws/b.md"]);
    expect(app.saves).toEqual([]);
  });

  it("keeps unsaved typing when its folder went", async () => {
    await openWorkspaces({ files: { "f/x.md": "x\n", "f/y.md": "y\n" }, folders: ["f"] });
    const { container } = render(<ShownNote />);
    typeInEditor(container, "typed ");
    app.deleteOnDisk("ws/f");
    await removed("f");
    expect(workspace().openFilePaths).toEqual(["f/x.md"]);
    expect(bufferOf("f/x.md")).toMatchObject({ content: "typed x\n", dirty: true });
    expect(workspace().files).toEqual([]);
  });
});

describe("deleting a note", () => {
  it("waits for its save, which has the last words", async () => {
    const { container } = render(<ShownNote />);
    typeInEditor(container, "typed ");
    const write = held();
    app.writing = write.promise;
    const deleted = store().deleteActiveFile();
    await settled();
    expect(files.deleteFile).not.toHaveBeenCalled();
    await act(async () => {
      write.release();
      await deleted;
    });
    expect(app.saves).toEqual([["ws/a.md", "typed alpha\n"]]);
    expect(app.files.has("ws/a.md")).toBe(false);
  });

  it("does not bring it back for what was typed meanwhile", async () => {
    const { container } = render(<ShownNote />);
    const gone = held();
    files.deleteFile.mockImplementationOnce(async (id: string, path: string) => {
      await fileCommands.deleteFile(id, path);
      await gone.promise;
    });
    const deleted = store().deleteActiveFile();
    await settled();
    typeInEditor(container, "late ");
    await act(async () => {
      gone.release();
      await deleted;
    });
    await settled();
    expect(app.files.has("ws/a.md")).toBe(false);
    expect(app.open).toEqual(["ws/b.md"]);
  });
});
