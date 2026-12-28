import { afterEach, beforeEach, expect, it, vi } from "vitest";

const files = vi.hoisted(() => ({
  writeFile: vi.fn(() => new Promise<never>(() => {})),
  keepUnsaved: vi.fn(async () => {}),
}));
vi.mock("../lib/ipc/filesClient", async (importOriginal) => ({ ...(await importOriginal<object>()), ...files }));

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

beforeEach(() => vi.useFakeTimers());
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
