import { beforeEach, expect, it, vi } from "vitest";
import type { WorkspaceCommentThread } from "../../features/comments/commentModel";
import { createWorkspaceFromPath } from "../workspace/workspaces";
import { commentsMovedElsewhere, persistComments, readComments } from "./commentSaves";
import { followMove } from "./moves";
import { useWorkspaceStore } from "../workspaceStore";

const { change, load } = vi.hoisted(() => ({ change: vi.fn(), load: vi.fn() }));
vi.mock("../../lib/ipc/commentsClient", () => ({ changeWorkspaceComments: change, loadWorkspaceComments: load }));

const { getState: get, setState: set } = useWorkspaceStore;
let folder = 0;
let id = "";

const comment = (name: string, body = name) => ({ id: name, body, filePath: "a.md", status: "open", updatedAt: 0 }) as WorkspaceCommentThread;
const comments = () => get().workspaces.find((item) => item.id === id)?.comments ?? [];
const setComments = (list: WorkspaceCommentThread[]) =>
  set((state) => ({ workspaces: state.workspaces.map((item) => (item.id === id ? { ...item, comments: list } : item)) }));

beforeEach(() => {
  change.mockReset().mockResolvedValue(undefined);
  load.mockReset().mockResolvedValue([]);
  folder += 1;
  const workspace = createWorkspaceFromPath(`/notes-${folder}`);
  id = workspace.id;
  const files = [{ relativePath: "a.md", lastModifiedMs: 0, sizeBytes: 0 }];
  set({ workspaces: [{ ...workspace, files }], activeWorkspaceId: id });
});

it("sends only what changed since the folder's comments were read", async () => {
  const kept = comment("kept");
  load.mockResolvedValue([kept, comment("gone")]);
  await readComments(set, get, id);
  setComments([kept, comment("new")]);
  persistComments(get, id);
  await vi.waitFor(() => expect(change).toHaveBeenCalledWith(id, { changed: [comment("new")], removed: ["gone"] }));
  persistComments(get, id);
  await readComments(set, get, id);
  expect(change).toHaveBeenCalledTimes(1);
});

it("sends a change again after a save that failed", async () => {
  change.mockRejectedValueOnce(new Error("the disk is full"));
  setComments([comment("mine")]);
  persistComments(get, id);
  await vi.waitFor(() => expect(change).toHaveBeenCalledTimes(1));
  persistComments(get, id);
  await vi.waitFor(() => expect(change).toHaveBeenCalledTimes(2));
  expect(change.mock.lastCall).toEqual([id, { changed: [comment("mine")], removed: [] }]);
});

it("keeps a change not saved yet when another window's are read", async () => {
  setComments([comment("mine")]);
  load.mockResolvedValue([comment("theirs")]);
  await readComments(set, get, id);
  expect(comments()).toEqual([comment("theirs"), comment("mine")]);
});

it("has nothing to send after another window moved the note", async () => {
  load.mockResolvedValue([comment("one")]);
  await readComments(set, get, id);
  commentsMovedElsewhere(get, id, "a.md", "b.md", 5);
  followMove(set, get, id, "a.md", "b.md", 5);
  expect(comments()[0].filePath).toBe("b.md");
  persistComments(get, id);
  await readComments(set, get, id);
  expect(change).not.toHaveBeenCalled();
});
