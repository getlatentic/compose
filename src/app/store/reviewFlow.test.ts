import { beforeEach, describe, expect, it, vi } from "vitest";

const reviewCleanup = vi.fn(async (_runId: string) => {});
const applyReviewChange = vi.fn(async (_runId: string, _change: unknown) => {});
let changed: Suggestion[] = [];
vi.mock("../../lib/ipc/filesClient", () => ({ scanWorkspace: vi.fn(async () => []) }));
vi.mock("../../lib/ipc/reviewClient", () => ({
  applyReviewChange: (...args: [string, unknown]) => applyReviewChange(...args),
  reviewCleanup: (runId: string) => reviewCleanup(runId),
  reviewDiff: () => Promise.resolve(changed),
  snapshotDiff: vi.fn(),
}));

const { findWorkspaceSuggestion, finishReviewRun, maybeCleanupReview, retireCarriedProposals, reviewChangeToDraft } = await import(
  "./reviewFlow"
);
type Suggestion = Record<string, unknown>;

function suggestion(over: Suggestion = {}): Suggestion {
  return {
    id: "s1",
    runId: "r1",
    filePath: "notes.md",
    title: "notes.md",
    kind: "rewrite",
    status: "pending",
    statusMessage: null,
    createdAt: 0,
    updatedAt: 0,
    originalText: "a",
    newText: "b",
    ...over,
  };
}

function storeWith(suggestions: Suggestion[]) {
  return () =>
    ({
      workspaces: [
        {
          id: "ws",
          chatThread: { messages: [{ id: "m1", suggestions }] },
        },
      ],
    }) as never;
}

beforeEach(() => {
  reviewCleanup.mockClear();
  applyReviewChange.mockClear();
});

describe("discarding a run's review sandbox", () => {
  it("keeps the sandbox while a change is still waiting on the user", () => {
    // The sandbox holds the agent's edits; the live files do not have them yet.
    // Discarding it while a suggestion is pending destroys work the user was
    // still deciding about, and the Accept button then has nothing to apply.
    maybeCleanupReview(storeWith([suggestion()]), "ws", "r1");
    expect(reviewCleanup).not.toHaveBeenCalled();
  });

  it("discards it once every change has been decided", () => {
    // The other half: never cleaning up leaves a temp copy of the workspace per
    // run for the rest of the session.
    maybeCleanupReview(storeWith([suggestion({ status: "accepted" })]), "ws", "r1");
    expect(reviewCleanup).toHaveBeenCalledWith("r1");
  });

  it("is not held open by another run's pending changes", () => {
    // Each run owns its own sandbox. Counting a sibling run's suggestions would
    // leak this one's for as long as the other stayed undecided.
    maybeCleanupReview(storeWith([suggestion({ runId: "r2" })]), "ws", "r1");
    expect(reviewCleanup).toHaveBeenCalledWith("r1");
  });

  it("is not held open by an inline edit, which has no sandbox", () => {
    // `replace` is applied to the loaded buffer, not through the review
    // session, so it can sit pending forever without owning a temp dir.
    maybeCleanupReview(storeWith([suggestion({ kind: "replace" })]), "ws", "r1");
    expect(reviewCleanup).toHaveBeenCalledWith("r1");
  });

  it("does nothing for a workspace that is no longer open", () => {
    maybeCleanupReview((() => ({ workspaces: [] })) as never, "ws", "r1");
    expect(reviewCleanup).not.toHaveBeenCalled();
  });
});

describe("turning a diffed file change into a review suggestion", () => {
  it("keeps the three kinds apart", () => {
    // The kind picks the action the card offers. A create shown as a delete
    // offers to remove a file that does not exist yet.
    const change = (kind: string) =>
      ({
        kind,
        relativePath: "notes.md",
        originalText: "a",
        newText: "b",
        originalSize: 1,
        newSize: 1,
        previewOmitted: false,
        stale: false,
      }) as never;

    expect(reviewChangeToDraft(change("created")).kind).toBe("create");
    expect(reviewChangeToDraft(change("deleted")).kind).toBe("delete");
    expect(reviewChangeToDraft(change("modified")).kind).toBe("rewrite");
    // Anything the backend adds later is a rewrite rather than a crash.
    expect(reviewChangeToDraft(change("something-new")).kind).toBe("rewrite");
  });
});

describe("finding a suggestion", () => {
  it("searches every message, not just the newest", () => {
    const workspace = {
      chatThread: {
        messages: [
          { id: "m1", suggestions: [suggestion({ id: "old" })] },
          { id: "m2", suggestions: [suggestion({ id: "new" })] },
        ],
      },
    } as never;
    expect(findWorkspaceSuggestion(workspace, "old")).not.toBeNull();
    expect(findWorkspaceSuggestion(workspace, "new")).not.toBeNull();
    expect(findWorkspaceSuggestion(workspace, "missing")).toBeNull();
  });
});

describe("retiring proposals a newer run carried forward", () => {
  function liveStore(suggestions: Suggestion[]) {
    let state = { workspaces: [{ id: "ws", chatThread: { messages: [{ id: "m1", suggestions }] } }] } as never;
    const get = () => state;
    const set = (update: (current: never) => Partial<never>) => {
      state = { ...(state as object), ...(update(state) as object) } as never;
    };
    return { get, set };
  }

  it("marks them replaced and frees their sandbox, leaving other proposals alone", () => {
    const { get, set } = liveStore([suggestion(), suggestion({ id: "s2", runId: "r2" })]);
    retireCarriedProposals(set as never, get as never, "ws", ["s1"]);
    const [first, second] = (get() as { workspaces: { chatThread: { messages: { suggestions: Suggestion[] }[] } }[] }).workspaces[0].chatThread
      .messages[0].suggestions;
    expect(first).toMatchObject({ status: "replaced" });
    expect(second).toMatchObject({ status: "pending" });
    expect(reviewCleanup).toHaveBeenCalledWith("r1");
    expect(reviewCleanup).not.toHaveBeenCalledWith("r2");
  });

  it("keeps the decision on one the writer accepted or rejected while the run was going", () => {
    const { get, set } = liveStore([suggestion({ status: "accepted" }), suggestion({ id: "s2", runId: "r2", status: "rejected" })]);
    retireCarriedProposals(set as never, get as never, "ws", ["s1", "s2"]);
    const [first, second] = (get() as { workspaces: { chatThread: { messages: { suggestions: Suggestion[] }[] } }[] }).workspaces[0].chatThread
      .messages[0].suggestions;
    expect(first).toMatchObject({ status: "accepted" });
    expect(second).toMatchObject({ status: "rejected" });
  });
});

describe("a run over two folders whose changes need no review", () => {
  const change = (relativePath: string, over: Suggestion = {}): Suggestion => ({
    workspaceId: "reading",
    relativePath,
    kind: "modified",
    originalText: "a",
    newText: "b",
    originalSize: 1,
    newSize: 1,
    previewOmitted: false,
    stale: false,
    ...over,
  });
  const chat = () => ({ id: "ws", files: [], chatThread: { messages: [{ id: "m1", role: "assistant", runId: "r1" }] } });

  async function finish(cancelled = false) {
    let state = { workspaces: [chat()], saveAllDirtyBuffers: async () => undefined } as never;
    const set = (update: (current: never) => object) => {
      state = { ...(state as object), ...update(state) } as never;
    };
    const plan = { folders: [], editGuard: "clone", landing: "applied" } as const;
    await finishReviewRun(set as never, (() => state) as never, { workspaceId: "ws", runId: "r1", plan, cancelled });
    return (state as { workspaces: ReturnType<typeof chat>[] }).workspaces[0].chatThread.messages[0] as Suggestion;
  }

  it("puts each in the folder it is of, and shows what it did", async () => {
    changed = [change("a.md"), change("a.md", { workspaceId: "ws" })];
    const message = await finish();
    expect(applyReviewChange.mock.calls).toEqual([
      ["r1", { workspaceId: "reading", relativePath: "a.md", isEdit: true }],
      ["r1", { workspaceId: "ws", relativePath: "a.md", isEdit: true }],
    ]);
    expect(message.appliedChanges).toMatchObject([{ workspaceId: "reading", filePath: "a.md" }, { workspaceId: "ws" }]);
    expect(reviewCleanup).toHaveBeenCalledWith("r1");
  });

  it("asks about a file the user changed meanwhile, or that would not take the change", async () => {
    changed = [change("typed.md", { stale: true }), change("locked.md"), change("fine.md")];
    applyReviewChange.mockImplementationOnce(() => Promise.reject(new Error("locked")));
    const message = await finish();
    expect(message.suggestions).toMatchObject([
      { filePath: "typed.md", status: "pending", workspaceId: "reading" },
      { filePath: "locked.md", status: "pending" },
    ]);
    expect(message.appliedChanges).toMatchObject([{ filePath: "fine.md" }]);
    expect(reviewCleanup).not.toHaveBeenCalled();
  });

  it("keeps what a stopped run did", async () => {
    changed = [change("a.md")];
    expect((await finish(true)).appliedChanges).toHaveLength(1);
  });
});
