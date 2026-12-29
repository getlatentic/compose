// @vitest-environment jsdom
//
// External files: the loose pseudo-workspace's lifecycle against the
// real store, with the IPC layer mocked. Covers the acceptance points that
// belong to the store: open-registers-and-focuses, IO routed by container,
// focus handoff on select/close, removal (incl. nav pruning), and boot
// hydration of the persisted list.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const externalFiles = vi.hoisted(() => ({
  externalAdd: vi.fn(),
  externalRemove: vi.fn(),
  externalSaveTabs: vi.fn(async () => {}),
  externalKeepUnsaved: vi.fn(async () => {}),
  externalList: vi.fn(async () => ({ files: [], openPaths: [], activePath: "" })),
  resolveOpenPath: vi.fn(),
}));
vi.mock("../../lib/ipc/externalFilesClient", () => externalFiles);

vi.mock("../../lib/ipc/liveNotesClient", async () => (await import("../../testing/appForTests")).liveNotesClient);
// Tab persistence for REAL workspaces goes through the workspace client; keep
// it inert so selectFile in tests doesn't hit Tauri.
vi.mock("../../lib/ipc/workspaceClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/workspaceClient")>();
  return {
    ...original,
    saveWorkspaceTabs: vi.fn(async () => {}),
    switchWorkspace: vi.fn(async () => ({})),
  };
});
vi.mock("../../lib/runtime/desktopRuntime", () => ({ isTauriRuntime: () => true }));

import { app } from "../../testing/appForTests";
import { held, openWorkspaces, settled, store, typeIn } from "../../testing/openNotesForTests";
import { useWorkspaceStore } from "../workspaceStore";
import { LOOSE_WORKSPACE_ID, createLooseWorkspace, createWorkspaceFromPath } from "../workspace/workspaces";
import { openWorkspaceFile } from "../workspace/tabs";

const NOTE = "/Users/someone/Downloads/readme.md";

function seedRealWorkspace() {
  const workspace = {
    ...createWorkspaceFromPath("/Users/someone/Notes"),
    id: "ws-1",
    files: [{ relativePath: "a.md", lastModifiedMs: 1, sizeBytes: 1 }],
  };
  useWorkspaceStore.setState({
    workspaces: [openWorkspaceFile(workspace, "a.md"), createLooseWorkspace()],
    activeWorkspaceId: "ws-1",
    focusedArea: "workspace",
    navHistory: [],
    navIndex: -1,
  });
}

function loose() {
  const found = useWorkspaceStore.getState().workspaces.find((w) => w.kind === "loose");
  if (!found) throw new Error("loose workspace missing");
  return found;
}

beforeEach(() => {
  vi.clearAllMocks();
  externalFiles.externalAdd.mockImplementation(async (path: string) => ({
    path,
    list: { files: [{ path, addedAtMs: 1 }], openPaths: [], activePath: "" },
  }));
  externalFiles.externalRemove.mockResolvedValue({ files: [], openPaths: [], activePath: "" });
  app.reset({ [NOTE]: "# external", "ws-1/a.md": "# workspace" });
  seedRealWorkspace();
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("openLooseFile", () => {
  it("registers the file, opens its tab focused, and reads via external IO", async () => {
    await useWorkspaceStore.getState().openLooseFile(NOTE);

    expect(externalFiles.externalAdd).toHaveBeenCalledWith(NOTE);
    expect(app.openings).toEqual([NOTE]);

    const state = useWorkspaceStore.getState();
    expect(state.focusedArea).toBe("loose");
    expect(loose().openFilePaths).toEqual([NOTE]);
    expect(loose().activeFilePath).toBe(NOTE);
    expect(loose().fileContents[NOTE]?.content).toBe("# external");
    // The real workspace stays the ACTIVE one throughout — the tree/chat
    // never leave it.
    expect(state.activeWorkspaceId).toBe("ws-1");
    // Tabs persisted to the external registry, not workspaces.json.
    expect(externalFiles.externalSaveTabs).toHaveBeenCalledWith([NOTE], NOTE);
  });

  it("keys the buffer on the canonical path the registry reports", async () => {
    const canonical = "/private/tmp/readme.md";
    app.files.set(canonical, "# external");
    externalFiles.externalAdd.mockResolvedValue({
      path: canonical,
      list: { files: [{ path: canonical, addedAtMs: 1 }], openPaths: [], activePath: "" },
    });

    await useWorkspaceStore.getState().openLooseFile("/tmp/readme.md");

    expect(loose().activeFilePath).toBe(canonical);
    expect(app.openings).toEqual([canonical]);
  });

  it("surfaces a failed add without focusing the loose area", async () => {
    externalFiles.externalAdd.mockRejectedValue(new Error("only Markdown files"));

    await useWorkspaceStore.getState().openLooseFile("/tmp/photo.png");

    expect(useWorkspaceStore.getState().focusedArea).toBe("workspace");
    expect(loose().openFilePaths).toEqual([]);
  });
});

describe("editor routing while a loose file is focused", () => {
  beforeEach(async () => {
    await useWorkspaceStore.getState().openLooseFile(NOTE);
  });

  it("activeFileBuffer reads the loose buffer; saveActiveFile writes external", async () => {
    expect(store().activeFileBuffer()?.content).toBe("# external");

    typeIn(NOTE, "edited ", LOOSE_WORKSPACE_ID);
    await store().saveActiveFile();
    expect(app.saves).toEqual([[NOTE, "edited # external"]]);
    expect(loose().fileContents[NOTE]?.dirty).toBe(false);
    // The real workspace's note is untouched by the focused edit.
    expect(app.files.get("ws-1/a.md")).toBe("# workspace");
  });

  it("selectFile hands focus back to the workspace", async () => {
    await store().selectFile("a.md");

    expect(store().focusedArea).toBe("workspace");
    expect(store().activeWorkspace()?.activeFilePath).toBe("a.md");
  });

  it("saveAllDirtyBuffers covers loose notes alongside workspace ones", async () => {
    typeIn(NOTE, "edited ", LOOSE_WORKSPACE_ID);
    await store().saveAllDirtyBuffers();
    expect(app.files.get(NOTE)).toBe("edited # external");
  });

  it("closing the focused loose tab returns focus to the workspace", () => {
    useWorkspaceStore.getState().closeLooseTab(NOTE);

    const state = useWorkspaceStore.getState();
    expect(state.focusedArea).toBe("workspace");
    expect(loose().openFilePaths).toEqual([]);
    expect(loose().activeFilePath).toBe("");
  });
});

describe("removeLooseFile", () => {
  it("drops the entry, its tab, and its nav entries; disk file is untouched", async () => {
    await useWorkspaceStore.getState().openLooseFile(NOTE);

    await useWorkspaceStore.getState().removeLooseFile(NOTE);

    expect(externalFiles.externalRemove).toHaveBeenCalledWith(NOTE);
    const state = useWorkspaceStore.getState();
    expect(state.focusedArea).toBe("workspace");
    expect(loose().files).toEqual([]);
    expect(loose().openFilePaths).toEqual([]);
    expect(
      state.navHistory.some(
        (entry) => entry.workspaceId === LOOSE_WORKSPACE_ID && entry.id === NOTE,
      ),
    ).toBe(false);
  });

  it("saves typed work before removing, so it isn't lost", async () => {
    await store().openLooseFile(NOTE);
    typeIn(NOTE, "last words ", LOOSE_WORKSPACE_ID);

    await store().removeLooseFile(NOTE);
    await settled();

    expect(app.files.get(NOTE)).toBe("last words # external");
    expect(externalFiles.externalKeepUnsaved).not.toHaveBeenCalled();
    expect(app.open).toEqual([]);
  });

  it("stays, and asks, when saving finds the file changed on disk", async () => {
    await store().openLooseFile(NOTE);
    typeIn(NOTE, "mine ", LOOSE_WORKSPACE_ID);
    const write = held();
    app.writing = write.promise;
    const removed = store().removeLooseFile(NOTE);
    await settled();
    app.changeOnDisk(NOTE, "theirs");
    write.release();
    await removed;

    expect(externalFiles.externalRemove).not.toHaveBeenCalled();
    expect(loose().fileContents[NOTE]).toMatchObject({ content: "mine # external", dirty: true, conflict: true });
  });
});

describe("removing a file whose user was asked which text to keep", () => {
  const copies = () => externalFiles.externalKeepUnsaved.mock.calls as unknown[][];

  beforeEach(async () => {
    await openWorkspaces({ id: "ws-1", files: { "a.md": "a" }, open: [] }, { id: LOOSE_WORKSPACE_ID, files: { [NOTE]: "n" } });
    useWorkspaceStore.setState({ focusedArea: "loose" });
    typeIn(NOTE, "typed ", LOOSE_WORKSPACE_ID);
    await settled();
    app.changeOnDisk(NOTE, "theirs");
  });

  it("puts what they typed in a copy, and leaves the file as it is", async () => {
    await store().removeLooseFile(NOTE);
    await settled();
    expect(copies()).toEqual([[NOTE, "typed n"]]);
    expect(app.files.get(NOTE)).toBe("theirs");
    expect(loose().files).toEqual([]);
    expect(app.open).toEqual([]);
  });

  it("has in it what was typed while the copy was made", async () => {
    const copy = held();
    externalFiles.externalKeepUnsaved.mockReturnValueOnce(copy.promise);
    const removed = store().removeLooseFile(NOTE);
    await settled();
    typeIn(NOTE, "more ", LOOSE_WORKSPACE_ID);
    copy.release();
    await removed;
    expect(copies().pop()).toEqual([NOTE, "more typed n"]);
  });

  it("makes one copy when clicked twice", async () => {
    await Promise.all([store().removeLooseFile(NOTE), store().removeLooseFile(NOTE)]);
    expect(copies()).toHaveLength(1);
  });

  it("keeps the file in the list when the copy fails", async () => {
    externalFiles.externalKeepUnsaved.mockRejectedValueOnce(new Error("read-only"));
    await store().removeLooseFile(NOTE);
    expect(externalFiles.externalRemove).not.toHaveBeenCalled();
    expect(loose().fileContents[NOTE].content).toBe("typed n");
    await settled();
    expect(app.open).toEqual([NOTE]);
  });

  it("closes the tab again when the file was opened while it was removed", async () => {
    const removal = held<{ files: never[]; openPaths: never[]; activePath: string }>();
    externalFiles.externalRemove.mockReturnValueOnce(removal.promise);
    const removed = store().removeLooseFile(NOTE);
    await settled();
    await store().selectLooseFile(NOTE);
    removal.release({ files: [], openPaths: [], activePath: "" });
    await removed;
    expect(loose().openFilePaths).toEqual([]);
    expect(store().focusedArea).toBe("workspace");
  });
});

describe("hydrateExternalFiles", () => {
  it("restores the list and its open tabs without stealing focus", () => {
    useWorkspaceStore.getState().hydrateExternalFiles({
      files: [{ path: NOTE, addedAtMs: 1 }],
      openPaths: [NOTE, "/gone/other.md"],
      activePath: NOTE,
    });

    const state = useWorkspaceStore.getState();
    expect(state.focusedArea).toBe("workspace");
    expect(loose().files.map((entry) => entry.relativePath)).toEqual([NOTE]);
    // Open paths are clamped to known entries.
    expect(loose().openFilePaths).toEqual([NOTE]);
    expect(loose().activeFilePath).toBe(NOTE);
  });

  it("survives workspace re-hydration (the loose workspace is carried over)", () => {
    useWorkspaceStore.getState().hydrateExternalFiles({
      files: [{ path: NOTE, addedAtMs: 1 }],
      openPaths: [NOTE],
      activePath: NOTE,
    });

    useWorkspaceStore.getState().hydrateWorkspaces({
      activeWorkspaceId: "ws-1",
      shownWorkspaceIds: ["ws-1"],
      onboarding: {},
      workspaces: [{ id: "ws-1", name: "Notes", path: "/Users/someone/Notes" }],
    });

    expect(loose().openFilePaths).toEqual([NOTE]);
    const workspaces = useWorkspaceStore.getState().workspaces;
    // Exactly one loose workspace, kept last.
    expect(workspaces.filter((w) => w.kind === "loose")).toHaveLength(1);
    expect(workspaces[workspaces.length - 1]?.kind).toBe("loose");
  });
});
