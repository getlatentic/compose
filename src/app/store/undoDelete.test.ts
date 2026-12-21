import { beforeEach, describe, expect, it, vi } from "vitest";
import { useToastStore } from "../../features/toast/toastStore";
import { offerUndoDelete, offerUndoDeleteFolder } from "./undoDelete";

const history = vi.hoisted(() => ({
  listVersions: vi.fn(),
  restoreVersion: vi.fn(),
}));
vi.mock("../../lib/ipc/historyClient", () => history);
const files = vi.hoisted(() => ({ restoreFolder: vi.fn() }));
vi.mock("../../lib/ipc/filesClient", () => files);

function fakeStore(activeId = "ws") {
  const calls: string[] = [];
  const store = {
    refreshWorkspaceTree: vi.fn(async () => void calls.push("refresh")),
    selectFile: vi.fn(async () => void calls.push("select")),
    activeWorkspace: () => ({ id: activeId }),
  };
  return { store, calls };
}

async function clickUndo() {
  const [toast] = useToastStore.getState().toasts;
  toast.action?.run();
  await vi.waitFor(() => expect(history.listVersions).toHaveBeenCalled());
  await new Promise((resolve) => setTimeout(resolve, 0));
}

describe("offerUndoDelete", () => {
  beforeEach(() => {
    useToastStore.setState({ toasts: [] });
    history.listVersions.mockReset();
    history.restoreVersion.mockReset();
  });

  it("offers an Undo that names the note, not its folder", () => {
    offerUndoDelete((() => fakeStore().store) as never, "ws", "Docs/Plan.md");
    const [toast] = useToastStore.getState().toasts;
    expect(toast.message).toBe("Plan.md");
    expect(toast.action?.label).toBe("Undo");
    expect(toast.timeoutMs).toBe(10_000);
  });

  it("restores the newest version, rescans, then opens the note", async () => {
    history.listVersions.mockResolvedValue([{ revisionId: "r2" }]);
    history.restoreVersion.mockResolvedValue({});
    const { store, calls } = fakeStore();
    offerUndoDelete((() => store) as never, "ws", "A.md");
    await clickUndo();

    expect(history.listVersions).toHaveBeenCalledWith("ws", "A.md", 1);
    expect(history.restoreVersion).toHaveBeenCalledWith("ws", "A.md", "r2");
    await vi.waitFor(() => expect(calls).toEqual(["refresh", "select"]));
  });

  it("does not open the note in another workspace the user switched to", async () => {
    history.listVersions.mockResolvedValue([{ revisionId: "r1" }]);
    history.restoreVersion.mockResolvedValue({});
    const { store } = fakeStore("other");
    offerUndoDelete((() => store) as never, "ws", "A.md");
    await clickUndo();

    await vi.waitFor(() => expect(store.refreshWorkspaceTree).toHaveBeenCalledWith("ws"));
    expect(store.selectFile).not.toHaveBeenCalled();
  });

  it("says so when no saved copy exists, and restores nothing", async () => {
    history.listVersions.mockResolvedValue([]);
    const { store } = fakeStore();
    offerUndoDelete((() => store) as never, "ws", "A.md");
    await clickUndo();

    await vi.waitFor(() =>
      expect(useToastStore.getState().toasts.some((t) => t.kind === "error")).toBe(true),
    );
    expect(history.restoreVersion).not.toHaveBeenCalled();
  });
});

describe("offerUndoDeleteFolder", () => {
  beforeEach(() => {
    useToastStore.setState({ toasts: [] });
    files.restoreFolder.mockReset();
  });

  it("moves the folder back out of the trash, then rescans", async () => {
    files.restoreFolder.mockResolvedValue(undefined);
    const { store } = fakeStore();
    offerUndoDeleteFolder((() => store) as never, "ws", "Year/Talks", "uuid-Talks");
    const [toast] = useToastStore.getState().toasts;
    expect(toast.title).toBe("Folder deleted");
    expect(toast.message).toBe("Talks");
    expect(toast.timeoutMs).toBe(10_000);
    toast.action?.run();

    await vi.waitFor(() => expect(store.refreshWorkspaceTree).toHaveBeenCalledWith("ws"));
    expect(files.restoreFolder).toHaveBeenCalledWith("ws", "Year/Talks", "uuid-Talks");
  });

  it("reports a refusal, such as the name being taken again, and does not rescan", async () => {
    files.restoreFolder.mockRejectedValue(new Error("Talks already exists"));
    const { store } = fakeStore();
    offerUndoDeleteFolder((() => store) as never, "ws", "Talks", "uuid-Talks");
    useToastStore.getState().toasts[0].action?.run();

    await vi.waitFor(() =>
      expect(useToastStore.getState().toasts.some((t) => t.message === "Talks already exists")).toBe(true),
    );
    expect(store.refreshWorkspaceTree).not.toHaveBeenCalled();
  });
});
