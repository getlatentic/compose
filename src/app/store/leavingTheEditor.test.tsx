// @vitest-environment jsdom
import { EditorView } from "@codemirror/view";
import { CodeMirrorMarkdownEditor } from "@latentic/live-markdown";
import { act, render } from "@testing-library/react";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const files = vi.hoisted(() => ({
  createFile: vi.fn(async () => ({ lastModifiedMs: 50 })),
  writeFile: vi.fn(async () => ({ lastModifiedMs: 60 })),
  readFile: vi.fn(),
  keepUnsaved: vi.fn(async () => {}),
  renameFile: vi.fn(async () => {}),
  deleteFile: vi.fn(async () => {}),
  deleteFolder: vi.fn(async () => null),
  moveFolder: vi.fn(async () => true),
}));
vi.mock("../../lib/ipc/filesClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/filesClient")>();
  return { ...original, ...files };
});
vi.mock("../../lib/ipc/workspaceClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/workspaceClient")>();
  return { ...original, saveWorkspaceTabs: vi.fn(async () => {}) };
});
const external = vi.hoisted(() => ({
  externalKeepUnsaved: vi.fn(async () => {}),
  externalWriteFile: vi.fn(async () => ({ lastModifiedMs: 2 })),
  externalRemove: vi.fn(async () => ({ files: [], openPaths: [], activePath: "" })),
}));
vi.mock("../../lib/ipc/externalFilesClient", async (importOriginal) => ({ ...(await importOriginal<object>()), ...external }));
vi.mock("../../lib/runtime/desktopRuntime", () => ({ isTauriRuntime: () => true }));

import { registerActiveEditorFlush } from "../../lib/editor/editorFlush";
import { useShownFileUpdate } from "../../features/editor/useShownFileUpdate";
import { applyFileBuffer } from "../workspace/files";
import { createWorkspaceFromPath } from "../workspace/workspaces";
import { openWorkspaceFile } from "../workspace/tabs";
import type { Workspace } from "../workspace/types";
import { LOOSE_WORKSPACE_ID } from "../workspace/workspaces";
import { useWorkspaceStore } from "../workspaceStore";

beforeAll(() => {
  // jsdom lays nothing out: CodeMirror's measure of the caret's text finds
  // no boxes.
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
});

function Host() {
  const workspace = useWorkspaceStore((state) => state.workspaces.find((w) => w.id === "ws"));
  const path = workspace?.activeFilePath ?? "";
  const update = useShownFileUpdate("ws", path);
  return (
    <CodeMirrorMarkdownEditor
      mode="wysiwyg"
      value={workspace?.fileContents[path]?.content ?? ""}
      filePath={path}
      onChange={update}
      onFlushReady={registerActiveEditorFlush}
    />
  );
}

const ws = () => useWorkspaceStore.getState().workspaces.find((w) => w.id === "ws")!;

beforeEach(() => {
  for (const mock of [...Object.values(files), ...Object.values(external)]) mock.mockClear();
  let workspace: Workspace = {
    ...createWorkspaceFromPath("/tmp/notes"),
    id: "ws",
    scanState: "ready",
    files: [
      { relativePath: "a.md", lastModifiedMs: 1, sizeBytes: 1 },
      { relativePath: "b.md", lastModifiedMs: 1, sizeBytes: 1 },
    ],
  };
  workspace = applyFileBuffer(workspace, "a.md", { content: "alpha\n", lastModifiedMs: 1 });
  workspace = applyFileBuffer(workspace, "b.md", { content: "beta\n", lastModifiedMs: 1 });
  workspace = openWorkspaceFile(openWorkspaceFile(workspace, "b.md"), "a.md");
  useWorkspaceStore.setState({ workspaces: [workspace], activeWorkspaceId: "ws", focusedArea: "workspace", navHistory: [], navIndex: -1, newNoteDir: "" });
});

function typeInEditor(container: HTMLElement, text: string) {
  const view = EditorView.findFromDOM(container.querySelector(".cm-editor") as HTMLElement)!;
  act(() => view.dispatch({ changes: { from: 0, insert: text }, userEvent: "input.type" }));
}


const pause = (ms: number) => act(() => new Promise<void>((resolve) => setTimeout(resolve, ms)));
const store = () => useWorkspaceStore.getState();

/** What an IPC call waits for, until the test lets it go. */
function held<T>() {
  let release!: (value: T) => void;
  const promise = new Promise<T>((resolve) => {
    release = resolve;
  });
  return { promise, release };
}

/** The editor on the note of whichever workspace is active. */
function ActiveHost() {
  const workspace = useWorkspaceStore((state) => state.workspaces.find((item) => item.id === state.activeWorkspaceId));
  const path = workspace?.activeFilePath ?? "";
  const update = useShownFileUpdate(workspace?.id ?? "", path);
  return (
    <CodeMirrorMarkdownEditor
      mode="wysiwyg"
      value={workspace?.fileContents[path]?.content ?? ""}
      filePath={path}
      onChange={update}
      onFlushReady={registerActiveEditorFlush}
    />
  );
}

function addOtherWorkspace() {
  const other: Workspace = {
    ...createWorkspaceFromPath("/tmp/other"),
    id: "other",
    scanState: "ready",
    files: [{ relativePath: "a.md", lastModifiedMs: 1, sizeBytes: 1 }],
  };
  const open = openWorkspaceFile(applyFileBuffer(other, "a.md", { content: "other\n", lastModifiedMs: 1 }), "a.md");
  useWorkspaceStore.setState({ workspaces: [ws(), open] });
}

describe("typing just before the note leaves the editor", () => {
  it.each([
    ["switching workspace", () => store().switchWorkspace("other")],
    [
      "opening a folder",
      () =>
        store().hydrateWorkspaces({
          activeWorkspaceId: "other",
          onboarding: store().onboarding,
          workspaces: store().workspaces.map((item) => ({ id: item.id, name: item.name, path: item.path, openFiles: ["a.md"], activeFile: "a.md" })) as never,
        }),
    ],
  ])("is saved when %s", async (_, leave) => {
    addOtherWorkspace();
    const { container } = render(<ActiveHost />);
    typeInEditor(container, "typed ");
    act(leave);
    await pause(20);
    expect(ws().fileContents["a.md"]).toMatchObject({ content: "typed alpha\n", dirty: false });
    expect(files.writeFile).toHaveBeenCalledWith("ws", "a.md", "typed alpha\n", 1, expect.anything());
  });

  it("is not written to a workspace the user removed", async () => {
    addOtherWorkspace();
    store().updateFileContent("ws", "a.md", "discarded\n");
    const { id, name, path } = store().workspaces.find((item) => item.id === "other")!;
    act(() =>
      store().hydrateWorkspaces({
        activeWorkspaceId: "other",
        onboarding: store().onboarding,
        workspaces: [{ id, name, path, openFiles: ["a.md"], activeFile: "a.md" }] as never,
      }),
    );
    await pause(5);
    expect(files.writeFile).not.toHaveBeenCalled();
  });

  it("moves with a note renamed meanwhile", async () => {
    const rename = held<void>();
    files.renameFile.mockReturnValueOnce(rename.promise);
    const { container } = render(<Host />);
    const renamed = store().renameActiveFile("c.md");
    await pause(20);
    typeInEditor(container, "late ");
    await act(async () => {
      rename.release();
      await renamed;
    });
    await pause(20);
    expect(ws().fileContents["c.md"]).toMatchObject({ content: "late alpha\n", dirty: false });
  });

  it("moves with a folder moved meanwhile", async () => {
    useWorkspaceStore.setState({ workspaces: [noteInFolder()] });
    const move = held<boolean>();
    files.moveFolder.mockReturnValueOnce(move.promise);
    const { container } = render(<Host />);
    const moved = store().moveFolder("f", "g");
    await pause(20);
    typeInEditor(container, "late ");
    await act(async () => {
      move.release(true);
      await moved;
    });
    await pause(20);
    expect(ws().fileContents["g/f/x.md"]).toMatchObject({ content: "late x\n", dirty: false });
  });
});

function noteInFolder(): Workspace {
  const workspace = { ...ws(), folders: ["f", "g"], files: [{ relativePath: "f/x.md", lastModifiedMs: 1, sizeBytes: 1 }] };
  return openWorkspaceFile(applyFileBuffer(workspace, "f/x.md", { content: "x\n", lastModifiedMs: 1 }), "f/x.md");
}

describe("a write under way", () => {
  it("ends before the folder of its closed note is deleted", async () => {
    useWorkspaceStore.setState({ workspaces: [noteInFolder()] });
    const write = held<{ lastModifiedMs: number }>();
    files.writeFile.mockReturnValueOnce(write.promise);
    store().updateFileContent("ws", "f/x.md", "typed x\n");
    const saved = store().saveActiveFile();
    store().closeFileTab("f/x.md");
    const deleted = store().deleteFolder("f");
    await pause(20);
    expect(files.deleteFolder).not.toHaveBeenCalled();
    await act(async () => {
      write.release({ lastModifiedMs: 70 });
      await Promise.all([saved, deleted]);
    });
    expect(files.deleteFolder).toHaveBeenCalledOnce();
  });

  it("is not another program's when the watcher reports it first", async () => {
    const write = held<{ lastModifiedMs: number }>();
    files.writeFile.mockReturnValueOnce(write.promise);
    render(<Host />);
    store().updateFileContent("ws", "a.md", "one\n");
    const saved = store().saveActiveFile();
    store().updateFileContent("ws", "a.md", "one two\n");
    const heard = store().handleFsEvent("ws", { kind: "modified", relativePath: "a.md", lastModifiedMs: 60 });
    await pause(20);
    expect(ws().fileContents["a.md"].conflict).toBe(false);
    await act(async () => {
      write.release({ lastModifiedMs: 60 });
      await Promise.all([saved, heard]);
    });
    expect(ws().fileContents["a.md"]).toMatchObject({ content: "one two\n", dirty: true, conflict: false });
  });
});

describe("the watcher reporting a move before it ends", () => {
  it("keeps what was typed in a moved folder", async () => {
    useWorkspaceStore.setState({ workspaces: [noteInFolder()] });
    const move = held<boolean>();
    files.moveFolder.mockReturnValueOnce(move.promise);
    const { container } = render(<Host />);
    const moved = store().moveFolder("f", "g");
    await pause(20);
    typeInEditor(container, "late ");
    const heard = store().handleFsEvent("ws", { kind: "removed", relativePath: "f", lastModifiedMs: null });
    await pause(20);
    await act(async () => {
      move.release(true);
      await Promise.all([moved, heard]);
    });
    await pause(20);
    expect(ws().fileContents["g/f/x.md"]).toMatchObject({ content: "late x\n", dirty: false });
  });

  it("saves what was typed in a renamed note", async () => {
    const rename = held<void>();
    files.renameFile.mockReturnValueOnce(rename.promise);
    const { container } = render(<Host />);
    const renamed = store().renameActiveFile("c.md");
    await pause(20);
    typeInEditor(container, "late ");
    const heard = store().handleFsEvent("ws", { kind: "removed", relativePath: "a.md", lastModifiedMs: null });
    await pause(20);
    await act(async () => {
      rename.release();
      await Promise.all([renamed, heard]);
    });
    await pause(20);
    expect(files.writeFile).toHaveBeenCalledWith("ws", "c.md", "late alpha\n", 1, expect.anything());
  });

  it("keeps a note another program deletes and writes again during a save", async () => {
    const write = held<{ lastModifiedMs: number }>();
    files.writeFile.mockReturnValueOnce(write.promise);
    store().updateFileContent("ws", "a.md", "one\n");
    const saved = store().saveActiveFile();
    const removed = store().handleFsEvent("ws", { kind: "removed", relativePath: "a.md", lastModifiedMs: null });
    const created = store().handleFsEvent("ws", { kind: "created", relativePath: "a.md", lastModifiedMs: 80, isDir: false });
    await act(async () => {
      write.release({ lastModifiedMs: 60 });
      await Promise.all([saved, removed, created]);
    });
    expect(ws().files.map((entry) => entry.relativePath)).toEqual(["a.md", "b.md"]);
  });

  it("keeps a note written again after its folder was deleted during two saves", async () => {
    const folder = noteInFolder();
    const both = applyFileBuffer(
      { ...folder, files: [...folder.files, { relativePath: "f/y.md", lastModifiedMs: 1, sizeBytes: 1 }] },
      "f/y.md",
      { content: "y\n", lastModifiedMs: 1 },
    );
    useWorkspaceStore.setState({ workspaces: [both] });
    const x = held<{ lastModifiedMs: number }>();
    const y = held<{ lastModifiedMs: number }>();
    files.writeFile.mockReturnValueOnce(x.promise).mockReturnValueOnce(y.promise);
    store().updateFileContent("ws", "f/x.md", "one\n");
    store().updateFileContent("ws", "f/y.md", "two\n");
    const saved = store().saveAllDirtyBuffers();
    const removed = store().handleFsEvent("ws", { kind: "removed", relativePath: "f", lastModifiedMs: null });
    const created = store().handleFsEvent("ws", { kind: "created", relativePath: "f/x.md", lastModifiedMs: 80, isDir: false });
    await act(async () => {
      x.release({ lastModifiedMs: 60 });
      await pause(5);
      y.release({ lastModifiedMs: 60 });
      await Promise.all([saved, removed, created]);
    });
    expect(ws().files.map((entry) => entry.relativePath)).toEqual(["f/x.md"]);
  });

  it("lists a renamed note once when its new name is reported first", async () => {
    const rename = held<void>();
    files.renameFile.mockReturnValueOnce(rename.promise);
    const renamed = store().renameActiveFile("c.md");
    await pause(5);
    const heard = store().handleFsEvent("ws", { kind: "created", relativePath: "c.md", lastModifiedMs: 2, isDir: false });
    await pause(5);
    await act(async () => {
      rename.release();
      await Promise.all([renamed, heard]);
    });
    expect(ws().files.map((entry) => entry.relativePath)).toEqual(["b.md", "c.md"]);
  });

  it("keeps unsaved typing when another program removes the folder", async () => {
    const workspace = noteInFolder();
    workspace.fileContents["f/x.md"] = { ...workspace.fileContents["f/x.md"], content: "typed x\n", dirty: true, conflict: true };
    useWorkspaceStore.setState({ workspaces: [workspace] });
    await act(() => store().handleFsEvent("ws", { kind: "removed", relativePath: "f", lastModifiedMs: null }));
    expect(ws().fileContents["f/x.md"]?.content).toBe("typed x\n");
    expect(ws().openFilePaths).toContain("f/x.md");
    expect(ws().files).toEqual([]);
  });
});

describe("removing an external file from the list", () => {
  const path = "/x/n.md";
  const loose = () => store().workspaces.find((item) => item.id === LOOSE_WORKSPACE_ID)!;

  beforeEach(() => {
    const base: Workspace = {
      ...createWorkspaceFromPath("/loose"),
      id: LOOSE_WORKSPACE_ID,
      kind: "loose",
      scanState: "ready",
      files: [{ relativePath: path, lastModifiedMs: 0, sizeBytes: 0 }],
    };
    const open = openWorkspaceFile(applyFileBuffer(base, path, { content: "n\n", lastModifiedMs: 1 }), path);
    open.fileContents[path] = { ...open.fileContents[path], content: "typed n\n", dirty: true, conflict: true };
    useWorkspaceStore.setState({ workspaces: [ws(), open], focusedArea: "loose" });
  });

  it("keeps typing that was never saved in a copy", async () => {
    await act(() => store().removeLooseFile(path));
    expect(external.externalKeepUnsaved).toHaveBeenCalledWith(path, "typed n\n");
    expect(external.externalWriteFile).not.toHaveBeenCalled();
    expect(loose().files).toEqual([]);
  });

  it("keeps what was typed while the copy was made", async () => {
    const copy = held<void>();
    external.externalKeepUnsaved.mockReturnValueOnce(copy.promise);
    const removed = store().removeLooseFile(path);
    store().updateFileContent(LOOSE_WORKSPACE_ID, path, "typed more n\n");
    await act(async () => {
      copy.release();
      await removed;
    });
    expect(external.externalKeepUnsaved).toHaveBeenLastCalledWith(path, "typed more n\n");
  });

  it("makes one copy when clicked twice", async () => {
    await act(() => Promise.all([store().removeLooseFile(path), store().removeLooseFile(path)]));
    expect(external.externalKeepUnsaved).toHaveBeenCalledOnce();
  });

  it("closes the tab again when the file was opened while it was removed", async () => {
    const removal = held<{ files: never[]; openPaths: never[]; activePath: string }>();
    external.externalRemove.mockReturnValueOnce(removal.promise);
    const removed = store().removeLooseFile(path);
    await pause(5);
    await act(() => store().selectLooseFile(path));
    await act(async () => {
      removal.release({ files: [], openPaths: [], activePath: "" });
      await removed;
    });
    expect(loose().openFilePaths).toEqual([]);
    expect(store().focusedArea).toBe("workspace");
  });

  it("keeps what was typed after the file was opened again meanwhile", async () => {
    const removal = held<{ files: never[]; openPaths: never[]; activePath: string }>();
    external.externalRemove.mockReturnValueOnce(removal.promise);
    const removed = store().removeLooseFile(path);
    await pause(5);
    const again = openWorkspaceFile(applyFileBuffer(loose(), path, { content: "n\n", lastModifiedMs: 1 }), path);
    useWorkspaceStore.setState({ workspaces: [ws(), again] });
    store().updateFileContent(LOOSE_WORKSPACE_ID, path, "typed again\n");
    await act(async () => {
      removal.release({ files: [], openPaths: [], activePath: "" });
      await removed;
    });
    expect(external.externalKeepUnsaved).toHaveBeenLastCalledWith(path, "typed again\n");
  });

  it("keeps the file in the list when the copy fails", async () => {
    external.externalKeepUnsaved.mockRejectedValueOnce(new Error("read-only"));
    await act(() => store().removeLooseFile(path));
    expect(external.externalRemove).not.toHaveBeenCalled();
    expect(loose().fileContents[path].content).toBe("typed n\n");
  });
});
