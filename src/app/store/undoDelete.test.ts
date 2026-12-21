import { beforeEach, describe, expect, it, vi } from "vitest";
import { useToastStore } from "../../features/toast/toastStore";
import { offerUndoDelete } from "./undoDelete";

const history = vi.hoisted(() => ({
  listVersions: vi.fn(),
  restoreVersion: vi.fn(),
}));
vi.mock("../../lib/ipc/historyClient", () => history);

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
