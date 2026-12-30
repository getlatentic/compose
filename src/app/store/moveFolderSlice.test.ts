// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

const ipc = vi.hoisted(() => ({ moveFolder: vi.fn() }));
vi.mock("../../lib/ipc/liveNotesClient", async () => (await import("../../testing/appForTests")).liveNotesClient);
const toast = vi.hoisted(() => ({ showErrorToast: vi.fn() }));
vi.mock("../../lib/ipc/filesClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/filesClient")>();
  return { ...original, moveFolder: ipc.moveFolder };
});
vi.mock("../../lib/ipc/workspaceClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/workspaceClient")>();
  return { ...original, saveWorkspaceTabs: vi.fn(async () => {}) };
});
vi.mock("../../features/toast/toastStore", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../features/toast/toastStore")>();
  return { ...original, showErrorToast: toast.showErrorToast };
});

import { app, fileCommands } from "../../testing/appForTests";
import { bufferOf, openWorkspaces, typeIn, workspace as ws } from "../../testing/openNotesForTests";
import { useWorkspaceStore } from "../workspaceStore";

const paths = () => ws().files.map((file) => file.relativePath).sort();

beforeEach(async () => {
  app.reset();
  ipc.moveFolder.mockReset().mockImplementation(fileCommands.moveFolder);
  toast.showErrorToast.mockClear();
  await openWorkspaces({
    files: { "Projects/Plan.md": "# Plan", "Projects/deep/Notes.md": "notes" },
    folders: ["Archive", "Projects", "Projects/deep"],
    open: ["Projects/Plan.md"],
  });
  useWorkspaceStore.setState({
    newNoteDir: "Projects/deep",
    navHistory: [{ kind: "file", id: "Projects/Plan.md", workspaceId: "ws" }],
    navIndex: 0,
  });
});

describe("moving a folder by dropping it on another", () => {
  it("re-points the tree and the open note, which keeps its unsaved edits", async () => {
    typeIn("Projects/Plan.md", "edited ");

    await useWorkspaceStore.getState().moveFolder("Projects", "Archive");

    expect(ipc.moveFolder).toHaveBeenCalledWith("ws", "Projects", "Archive/Projects");
    expect(paths()).toEqual(["Archive/Projects/Plan.md", "Archive/Projects/deep/Notes.md"]);
    expect(ws().folders).toEqual(["Archive", "Archive/Projects", "Archive/Projects/deep"]);
    expect(ws().activeFilePath).toBe("Archive/Projects/Plan.md");
    expect(bufferOf("Archive/Projects/Plan.md").content).toBe("edited # Plan");
    await app.autosave();
    expect(app.saves).toEqual([["ws/Archive/Projects/Plan.md", "edited # Plan"]]);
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
