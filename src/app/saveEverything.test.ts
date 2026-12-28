import { afterEach, beforeEach, expect, it, vi } from "vitest";

const files = vi.hoisted(() => ({
  writeFile: vi.fn(() => new Promise<never>(() => {})),
  keepUnsaved: vi.fn(async () => {}),
}));
vi.mock("../lib/ipc/filesClient", async (importOriginal) => ({ ...(await importOriginal<object>()), ...files }));

import { registerActiveEditorFlush } from "../lib/editor/editorFlush";
import { saveEverything } from "./saveEverything";
import { applyFileBuffer } from "./workspace/files";
import type { Workspace } from "./workspace/types";
import { createWorkspaceFromPath } from "./workspace/workspaces";
import { useWorkspaceStore } from "./workspaceStore";

function withUnsaved(workspace: Workspace, path: string, content: string, conflict: boolean): Workspace {
  const open = applyFileBuffer(workspace, path, { content, lastModifiedMs: 1 });
  open.fileContents[path] = { ...open.fileContents[path], dirty: true, conflict };
  return { ...open, files: [...open.files, { relativePath: path, lastModifiedMs: 1, sizeBytes: 1 }] };
}

beforeEach(() => {
  vi.useFakeTimers();
  files.writeFile.mockClear();
  files.keepUnsaved.mockClear();
});
afterEach(() => vi.useRealTimers());

it("a save that never ends does not keep any note from its copy", async () => {
  let workspace: Workspace = { ...createWorkspaceFromPath("/notes"), id: "ws" };
  workspace = withUnsaved(workspace, "stuck.md", "typed", false);
  workspace = withUnsaved(workspace, "asked.md", "mine", true);
  useWorkspaceStore.setState({ workspaces: [workspace], activeWorkspaceId: "ws" });

  const saved = saveEverything();
  await vi.advanceTimersByTimeAsync(3000);
  await saved;

  expect(files.keepUnsaved).toHaveBeenCalledWith("ws", "stuck.md", "typed");
  expect(files.keepUnsaved).toHaveBeenCalledWith("ws", "asked.md", "mine");
});

it("typing during the save is saved too", async () => {
  let workspace: Workspace = { ...createWorkspaceFromPath("/notes"), id: "ws" };
  workspace = withUnsaved(workspace, "slow.md", "one", false);
  useWorkspaceStore.setState({ workspaces: [workspace], activeWorkspaceId: "ws" });
  files.writeFile.mockImplementationOnce(async () => {
    await new Promise((resolve) => setTimeout(resolve, 1000));
    return { lastModifiedMs: 2 } as never;
  });
  files.writeFile.mockImplementationOnce(async () => ({ lastModifiedMs: 3 }) as never);

  const saved = saveEverything();
  registerActiveEditorFlush(() => {
    registerActiveEditorFlush(null);
    useWorkspaceStore.getState().updateFileContent("ws", "slow.md", "one two");
  });
  await vi.advanceTimersByTimeAsync(3000);
  await saved;

  expect(files.writeFile).toHaveBeenLastCalledWith("ws", "slow.md", "one two", 2, expect.anything());
  expect(files.keepUnsaved).not.toHaveBeenCalled();
});

it("typing during a save that never ends is in the copy", async () => {
  const workspace = withUnsaved({ ...createWorkspaceFromPath("/notes"), id: "ws" }, "stuck-too.md", "one", false);
  useWorkspaceStore.setState({ workspaces: [workspace], activeWorkspaceId: "ws" });

  const saved = saveEverything();
  registerActiveEditorFlush(() => useWorkspaceStore.getState().updateFileContent("ws", "stuck-too.md", "one two"));
  await vi.advanceTimersByTimeAsync(3000);
  await saved;
  registerActiveEditorFlush(null);

  expect(files.keepUnsaved).toHaveBeenLastCalledWith("ws", "stuck-too.md", "one two");
});

it("a copy that never ends does not hold up leaving", async () => {
  const workspace = withUnsaved({ ...createWorkspaceFromPath("/notes"), id: "ws" }, "asked.md", "mine", true);
  useWorkspaceStore.setState({ workspaces: [workspace], activeWorkspaceId: "ws" });
  files.keepUnsaved.mockReturnValueOnce(new Promise<never>(() => {}));

  const left = vi.fn();
  void saveEverything().then(left);
  await vi.advanceTimersByTimeAsync(5000);
  expect(left).toHaveBeenCalledOnce();
});
