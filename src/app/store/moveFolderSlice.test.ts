// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

const ipc = vi.hoisted(() => ({
  moveFolder: vi.fn(async (..._args: unknown[]) => true),
  writeFile: vi.fn(async (..._args: unknown[]) => ({ lastModifiedMs: 9 })),
}));
const toast = vi.hoisted(() => ({ showErrorToast: vi.fn() }));
vi.mock("../../lib/ipc/filesClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/filesClient")>();
  return { ...original, moveFolder: ipc.moveFolder, writeFile: ipc.writeFile };
});
vi.mock("../../lib/ipc/workspaceClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/workspaceClient")>();
  return { ...original, saveWorkspaceTabs: vi.fn(async () => {}) };
});
vi.mock("../../features/toast/toastStore", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../features/toast/toastStore")>();
  return { ...original, showErrorToast: toast.showErrorToast };
});

import { useWorkspaceStore } from "../workspaceStore";
import { applyFileBuffer, markBufferDirty } from "../workspace/files";
import { createWorkspaceFromPath } from "../workspace/workspaces";

const entry = (relativePath: string) => ({ relativePath, lastModifiedMs: 1, sizeBytes: 1 });

function seed() {
  const base = {
    ...createWorkspaceFromPath("/tmp/notes"),
    id: "ws",
    files: [entry("Projects/Plan.md"), entry("Projects/deep/Notes.md")],
    folders: ["Archive", "Projects", "Projects/deep"],
    openFilePaths: ["Projects/Plan.md"],
    activeFilePath: "Projects/Plan.md",
  };
  const withBuffer = markBufferDirty(
    applyFileBuffer(base, "Projects/Plan.md", { content: "# Plan", lastModifiedMs: 1 }),
    "Projects/Plan.md",
    "# Plan, edited",
  );
  useWorkspaceStore.setState({
    workspaces: [withBuffer],
    activeWorkspaceId: "ws",
    newNoteDir: "Projects/deep",
    navHistory: [{ kind: "file", id: "Projects/Plan.md", workspaceId: "ws" }],
    navIndex: 0,
  });
}

const ws = () => useWorkspaceStore.getState().workspaces.find((w) => w.id === "ws")!;
const paths = () => ws().files.map((file) => file.relativePath).sort();

beforeEach(() => {
  ipc.moveFolder.mockClear();
  ipc.writeFile.mockClear();
  toast.showErrorToast.mockClear();
  seed();
});

describe("moving a folder by dropping it on another", () => {
  it("saves unsaved edits, moves it on disk, then re-points the tree and the open note", async () => {
    ipc.moveFolder.mockImplementationOnce(async () => {
      expect(ipc.writeFile).toHaveBeenCalledWith("ws", "Projects/Plan.md", "# Plan, edited", 1, expect.anything());
      return true;
    });

    await useWorkspaceStore.getState().moveFolder("Projects", "Archive");

    expect(ipc.moveFolder).toHaveBeenCalledWith("ws", "Projects", "Archive/Projects");
    expect(paths()).toEqual(["Archive/Projects/Plan.md", "Archive/Projects/deep/Notes.md"]);
    expect(ws().folders).toEqual(["Archive", "Archive/Projects", "Archive/Projects/deep"]);
    expect(ws().activeFilePath).toBe("Archive/Projects/Plan.md");
    expect(useWorkspaceStore.getState().newNoteDir).toBe("Archive/Projects/deep");
    expect(useWorkspaceStore.getState().navHistory[0]?.id).toBe("Archive/Projects/Plan.md");
  });

  it("moves it to the top of the workspace", async () => {
    await useWorkspaceStore.getState().moveFolder("Projects/deep", "");

    expect(ipc.moveFolder).toHaveBeenCalledWith("ws", "Projects/deep", "deep");
    expect(paths()).toEqual(["Projects/Plan.md", "deep/Notes.md"]);
  });

  it.each([
    ["itself", "Projects"],
    ["one of its own folders", "Projects/deep"],
  ])("refuses a drop on %s", async (_where, into) => {
    await useWorkspaceStore.getState().moveFolder("Projects", into);

    expect(ipc.moveFolder).not.toHaveBeenCalled();
    expect(toast.showErrorToast).toHaveBeenCalledWith("A folder can't be moved into itself.");
    expect(paths()).toEqual(["Projects/Plan.md", "Projects/deep/Notes.md"]);
  });

  it("does nothing when dropped on the folder it is already in", async () => {
    await useWorkspaceStore.getState().moveFolder("Projects/deep", "Projects");

    expect(ipc.moveFolder).not.toHaveBeenCalled();
    expect(toast.showErrorToast).not.toHaveBeenCalled();
  });

  it("leaves the tree as it was when the name is taken", async () => {
    ipc.moveFolder.mockRejectedValueOnce(new Error("Archive/Projects already exists"));

    await useWorkspaceStore.getState().moveFolder("Projects", "Archive");

    expect(toast.showErrorToast).toHaveBeenCalledWith("Archive/Projects already exists");
    expect(paths()).toEqual(["Projects/Plan.md", "Projects/deep/Notes.md"]);
    expect(ws().activeFilePath).toBe("Projects/Plan.md");
  });
});
