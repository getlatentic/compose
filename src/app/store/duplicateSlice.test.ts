// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

const ipc = vi.hoisted(() => ({
  duplicatePath: vi.fn(),
  writeFile: vi.fn(async (..._args: unknown[]) => ({ lastModifiedMs: 9 })),
}));
vi.mock("../../lib/ipc/filesClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/filesClient")>();
  return { ...original, duplicatePath: ipc.duplicatePath, writeFile: ipc.writeFile };
});
vi.mock("../../lib/ipc/workspaceClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/workspaceClient")>();
  return { ...original, saveWorkspaceTabs: vi.fn(async () => {}) };
});

import { useWorkspaceStore } from "../workspaceStore";
import { applyFileBuffer, markBufferDirty } from "../workspace/files";
import { createWorkspaceFromPath } from "../workspace/workspaces";

const entry = (relativePath: string) => ({ relativePath, lastModifiedMs: 1, sizeBytes: 1 });

function seed() {
  const base = {
    ...createWorkspaceFromPath("/tmp/notes"),
    id: "ws",
    files: [entry("Projects/Plan.md")],
    folders: ["Projects"],
  };
  const withBuffer = markBufferDirty(applyFileBuffer(base, "Projects/Plan.md", { content: "# Plan", lastModifiedMs: 1 }), "Projects/Plan.md", "# Plan, edited");
  useWorkspaceStore.setState({ workspaces: [withBuffer], activeWorkspaceId: "ws" });
}

const ws = () => useWorkspaceStore.getState().workspaces.find((w) => w.id === "ws")!;

beforeEach(() => {
  ipc.duplicatePath.mockReset();
  ipc.writeFile.mockClear();
  seed();
});

describe("duplicating from the tree", () => {
  it("saves unsaved edits first, so the copy has them", async () => {
    ipc.duplicatePath.mockImplementation(async () => {
      expect(ipc.writeFile).toHaveBeenCalledWith("ws", "Projects/Plan.md", "# Plan, edited", 1, expect.anything());
      return { relativePath: "Projects/Plan copy.md", files: [entry("Projects/Plan copy.md")], folders: [] };
    });

    await useWorkspaceStore.getState().duplicatePath("Projects/Plan.md");

    expect(ipc.duplicatePath).toHaveBeenCalledWith("ws", "Projects/Plan.md");
    expect(ws().files.map((file) => file.relativePath)).toEqual(["Projects/Plan copy.md", "Projects/Plan.md"]);
  });

  it("adds a folder copy's notes and folders once, whatever the watcher added first", async () => {
    ipc.duplicatePath.mockImplementation(async () => {
      // The watcher saw one of the new notes before the command returned.
      useWorkspaceStore.setState({ workspaces: [{ ...ws(), files: [...ws().files, entry("Projects copy/Plan.md")] }] });
      return {
        relativePath: "Projects copy",
        files: [entry("Projects copy/Plan.md")],
        folders: ["Projects copy", "Projects copy/Empty"],
      };
    });

    await useWorkspaceStore.getState().duplicatePath("Projects");

    expect(ws().files.map((file) => file.relativePath)).toEqual(["Projects copy/Plan.md", "Projects/Plan.md"]);
    expect(ws().folders).toEqual(["Projects", "Projects copy", "Projects copy/Empty"]);
  });

  it("leaves the tree as it was when the copy fails", async () => {
    ipc.duplicatePath.mockRejectedValue(new Error("disk full"));
    await useWorkspaceStore.getState().duplicatePath("Projects/Plan.md");
    expect(ws().files.map((file) => file.relativePath)).toEqual(["Projects/Plan.md"]);
  });
});
