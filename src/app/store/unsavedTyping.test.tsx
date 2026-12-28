// @vitest-environment jsdom
import { EditorView } from "@codemirror/view";
import { CodeMirrorMarkdownEditor } from "@latentic/live-markdown";
import { act, render } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const files = vi.hoisted(() => ({
  createFile: vi.fn(async () => ({ lastModifiedMs: 50 })),
  writeFile: vi.fn(async () => ({ lastModifiedMs: 60 })),
  readFile: vi.fn(),
  keepUnsaved: vi.fn(async () => {}),
  renameFile: vi.fn(async () => {}),
  deleteFile: vi.fn(async () => {}),
}));
vi.mock("../../lib/ipc/filesClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/filesClient")>();
  return { ...original, ...files };
});
vi.mock("../../lib/ipc/workspaceClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/workspaceClient")>();
  return { ...original, saveWorkspaceTabs: vi.fn(async () => {}) };
});
vi.mock("../../lib/runtime/desktopRuntime", () => ({ isTauriRuntime: () => true }));

import { FileConflictError } from "../../lib/ipc/filesClient";
import { registerActiveEditorFlush } from "../../lib/editor/editorFlush";
import { useShownFileUpdate } from "../../features/editor/useShownFileUpdate";
import { applyFileBuffer } from "../workspace/files";
import { createWorkspaceFromPath } from "../workspace/workspaces";
import { openWorkspaceFile } from "../workspace/tabs";
import type { Workspace } from "../workspace/types";
import { useAutosave } from "../../features/editor/useAutosave";
import { startReviewRun } from "./reviewRun";
import { saveEverything } from "../saveEverything";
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
  const buffer = workspace?.fileContents[path];
  useAutosave(buffer?.content ?? "", buffer?.dirty ?? false);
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
  for (const mock of Object.values(files)) mock.mockClear();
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

/** Another program, or an assistant, saved `a.md` as `content`. */
async function diskChanges(content: string, lastModifiedMs = 100) {
  files.readFile.mockResolvedValue({ content, lastModifiedMs });
  await act(() => useWorkspaceStore.getState().handleFsEvent("ws", { kind: "modified", relativePath: "a.md", lastModifiedMs }));
}

const note = () => ws().fileContents["a.md"];
const pause = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

describe("typing not saved yet, when the note changes on disk", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("is kept, and the user is asked, even for keys the editor has not handed over", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "typed ");
    await diskChanges("assistant\n");
    expect(note()).toMatchObject({ content: "typed alpha\n", dirty: true, conflict: true });
    expect(container.textContent).toContain("typed alpha");
  });

  it("is kept when it was typed while the new text was being read", async () => {
    const { container } = render(<Host />);
    let answer = (_: { content: string; lastModifiedMs: number }) => {};
    files.readFile.mockReturnValue(new Promise((resolve) => { answer = resolve; }));
    const event = useWorkspaceStore.getState().handleFsEvent("ws", { kind: "modified", relativePath: "a.md", lastModifiedMs: 100 });
    typeInEditor(container, "typed ");
    await act(async () => {
      answer({ content: "assistant\n", lastModifiedMs: 100 });
      await event;
    });
    expect(note()).toMatchObject({ content: "typed alpha\n", dirty: true, conflict: true });
  });

  it("is not written over the file until the user answers, however long they type on", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "typed ");
    await diskChanges("other app\n");
    typeInEditor(container, "more ");
    await pause(5000);
    expect(files.writeFile).not.toHaveBeenCalled();

    await act(() => useWorkspaceStore.getState().saveActiveFile());
    expect(files.writeFile).toHaveBeenCalledWith("ws", "a.md", "more typed alpha\n", null, expect.anything());
    expect(note()).toMatchObject({ dirty: false, conflict: false });
  });

  it("is not written over the file by going to another note", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "typed ");
    await diskChanges("other app\n");
    files.readFile.mockResolvedValue({ content: "beta\n", lastModifiedMs: 1 });
    await act(() => useWorkspaceStore.getState().selectFile("b.md"));
    expect(files.writeFile).not.toHaveBeenCalled();
    expect(note()).toMatchObject({ content: "typed alpha\n", dirty: true, conflict: true });
  });
});

describe("starting an assistant run", () => {
  it("first saves what is on screen, so the assistant reads it", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "typed ");
    const { setState: set, getState: get } = useWorkspaceStore;
    await act(() => startReviewRun({ set, get, workspace: ws(), runId: "run", editGuard: "snapshot", feedback: null }));
    expect(files.writeFile).toHaveBeenCalledExactlyOnceWith("ws", "a.md", "typed alpha\n", 1, expect.anything());
    expect(note()).toMatchObject({ dirty: false });
  });
});

describe("leaving before choosing a text", () => {
  it("keeps both: the file as it is, and what was typed beside it", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "typed ");
    await diskChanges("other app\n");
    typeInEditor(container, "more ");
    await act(() => Promise.all([saveEverything(), saveEverything()]));
    await act(() => saveEverything());
    expect(files.writeFile).not.toHaveBeenCalled();
    expect(files.keepUnsaved).toHaveBeenCalledExactlyOnceWith("ws", "a.md", "more typed alpha\n");
  });

  it("keeps what was typed when the save on leaving is what finds the change", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "typed ");
    files.writeFile.mockRejectedValueOnce(new FileConflictError(100));
    await act(() => saveEverything());
    expect(files.keepUnsaved).toHaveBeenCalledExactlyOnceWith("ws", "a.md", "typed alpha\n");
  });
});

describe("leaving with a note that could not be saved", () => {
  it("keeps what was typed when another program deleted the note", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "typed ");
    await act(() => useWorkspaceStore.getState().handleFsEvent("ws", { kind: "removed", relativePath: "a.md", lastModifiedMs: null }));
    files.readFile.mockResolvedValue({ content: "beta\n", lastModifiedMs: 1 });
    await act(() => useWorkspaceStore.getState().selectFile("b.md"));
    await act(() => saveEverything());
    expect(files.writeFile).not.toHaveBeenCalled();
    expect(files.keepUnsaved).toHaveBeenCalledExactlyOnceWith("ws", "a.md", "typed alpha\n");
  });

  it("does not bring the deleted note back when its tab is renamed", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "typed ");
    await act(() => useWorkspaceStore.getState().handleFsEvent("ws", { kind: "removed", relativePath: "a.md", lastModifiedMs: null }));
    await act(() => useWorkspaceStore.getState().renameActiveFile("c.md"));
    expect(files.writeFile).not.toHaveBeenCalled();
    expect(ws().fileContents["c.md"]).toMatchObject({ content: "typed alpha\n", dirty: true });
  });

  it("does not leave before the copy another request began is written", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "typed ");
    await diskChanges("other app\n");
    let written = () => {};
    files.keepUnsaved.mockReturnValueOnce(new Promise<void>((resolve) => { written = resolve; }));
    const first = saveEverything();
    let left = false;
    const second = saveEverything().then(() => { left = true; });
    await act(() => new Promise((resolve) => setTimeout(resolve, 20)));
    expect(left).toBe(false);
    written();
    await act(() => Promise.all([first, second]));
    expect(files.keepUnsaved).toHaveBeenCalledTimes(1);
  });
});

describe("saving", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("leaves what was typed during the write unsaved, and saves it next", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "one ");
    let written = (_: { lastModifiedMs: number }) => {};
    files.writeFile.mockReturnValueOnce(new Promise((resolve) => { written = resolve; }));
    const save = useWorkspaceStore.getState().saveActiveFile();
    typeInEditor(container, "two ");
    await pause(600);
    await act(async () => {
      written({ lastModifiedMs: 70 });
      await save;
    });
    expect(note()).toMatchObject({ content: "two one alpha\n", dirty: true, lastModifiedMs: 70 });
    await pause(2000);
    expect(files.writeFile).toHaveBeenLastCalledWith("ws", "a.md", "two one alpha\n", 70, expect.anything());
    expect(note().dirty).toBe(false);
  });

  it("does not take its own write for another program's", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "one ");
    let written = (_: { lastModifiedMs: number }) => {};
    files.writeFile.mockReturnValueOnce(new Promise((resolve) => { written = resolve; }));
    const first = useWorkspaceStore.getState().saveActiveFile();
    const second = useWorkspaceStore.getState().saveActiveFile();
    expect(files.writeFile).toHaveBeenCalledTimes(1);
    await act(async () => {
      written({ lastModifiedMs: 70 });
      await Promise.all([first, second]);
    });
    for (const call of files.writeFile.mock.calls.slice(1)) expect((call as unknown[])[3]).toBe(70);
    expect(note()).toMatchObject({ dirty: false, conflict: false });
  });

  it("does not write over the file when an earlier write finds it changed", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "one ");
    let refuse = (_: Error) => {};
    files.writeFile.mockReturnValueOnce(new Promise((_, reject) => { refuse = reject; }));
    const first = useWorkspaceStore.getState().saveActiveFile({ implicit: true });
    typeInEditor(container, "two ");
    const later = [useWorkspaceStore.getState().saveActiveFile(), useWorkspaceStore.getState().saveAllDirtyBuffers()];
    await act(async () => {
      refuse(new FileConflictError(100));
      await Promise.all([first, ...later]);
    });
    expect(files.writeFile).toHaveBeenCalledTimes(1);
    expect(note()).toMatchObject({ content: "two one alpha\n", dirty: true, conflict: true });
  });

  it.each([
    ["a rename", () => useWorkspaceStore.getState().renameActiveFile("c.md"), files.renameFile],
    ["a delete", () => useWorkspaceStore.getState().deleteActiveFile(), files.deleteFile],
  ])("ends before %s moves the file away, with the last words in it", async (_, move, moved) => {
    const { container } = render(<Host />);
    typeInEditor(container, "one ");
    let written = (_: { lastModifiedMs: number }) => {};
    files.writeFile.mockReturnValueOnce(new Promise((resolve) => { written = resolve; }));
    const save = useWorkspaceStore.getState().saveActiveFile();
    typeInEditor(container, "two ");
    const moving = move();
    await pause(0);
    expect(moved).not.toHaveBeenCalled();
    await act(async () => {
      written({ lastModifiedMs: 70 });
      await Promise.all([save, moving]);
    });
    expect(moved).toHaveBeenCalledTimes(1);
    const kept = ws().fileContents["c.md"]?.content ?? (files.writeFile.mock.lastCall as unknown[])[2];
    expect(kept).toBe("two one alpha\n");
  });

  it.each([
    ["renamed", () => useWorkspaceStore.getState().renameActiveFile("c.md"), files.renameFile],
    ["deleted", () => useWorkspaceStore.getState().deleteActiveFile(), files.deleteFile],
  ])("does not bring the old file back when it comes due while the note is being %s", async (_, move, moved) => {
    const { container } = render(<Host />);
    let done = () => {};
    moved.mockReturnValueOnce(new Promise<void>((resolve) => { done = resolve; }));
    const moving = move();
    await pause(0);
    expect(moved).toHaveBeenCalledTimes(1);
    typeInEditor(container, "late ");
    await pause(600);
    await pause(2000);
    expect(files.writeFile).not.toHaveBeenCalled();
    await act(async () => {
      done();
      await moving;
    });
    await pause(600);
    await pause(2000);
    const paths = files.writeFile.mock.calls.map((call) => (call as unknown[])[1]);
    expect(paths).toEqual(ws().fileContents["c.md"] ? ["c.md"] : []);
  });

  it("puts the last words in a deleted note, even when it also changed on disk", async () => {
    const { container } = render(<Host />);
    typeInEditor(container, "typed ");
    files.writeFile.mockRejectedValueOnce(new FileConflictError(100));
    await act(() => useWorkspaceStore.getState().deleteActiveFile());
    expect(files.writeFile).toHaveBeenLastCalledWith("ws", "a.md", "typed alpha\n", null, expect.anything());
    expect(files.deleteFile).toHaveBeenCalledTimes(1);
  });
});
