import { describe, expect, it } from "vitest";

import { addFileContextItem, setCommentsChatContext } from "./chatContext";
import { fileProblems, hasFile, moveInChats, removeFromChats, type ChatFile } from "./chatFiles";
import type { Workspace } from "./types";
import { createLooseWorkspace, createWorkspaceFromPath } from "./workspaces";

const entry = (relativePath: string) => ({ relativePath, lastModifiedMs: 0, sizeBytes: 0 });
const folder = (id: string, ...paths: string[]): Workspace => ({
  ...createWorkspaceFromPath(`/${id}`),
  id,
  files: paths.map(entry),
  scanState: "ready",
});
const holding = (workspace: Workspace, ...files: [string, string][]): Workspace => ({
  ...workspace,
  chatThread: files.reduce((thread, [id, path]) => addFileContextItem(thread, id, path, path), workspace.chatThread),
});
const held = (workspace: Workspace) => workspace.chatThread.contextItems.map((item) => `${item.workspaceId}/${item.path}`);

describe("a file of a chat", () => {
  const { contextItems } = holding(folder("a"), ["a", "same.md"], ["a", "/out/side.md"]).chatThread;

  it("is not the one of that name in another folder", () => {
    expect(hasFile(contextItems, { workspaceId: "a", path: "same.md" })).toBe(true);
    expect(hasFile(contextItems, { workspaceId: "b", path: "same.md" })).toBe(false);
  });

  it("is known by its full path alone where it is in no folder", () => {
    expect(hasFile(contextItems, { workspaceId: "loose", path: "/out/side.md" })).toBe(true);
  });
});

describe("the problems of a chat's files", () => {
  const chat = holding(folder("a", "kept.md"), ["a", "kept.md"], ["a", "gone.md"], ["b", "kept.md"], ["b", "there.md"]);
  const problems = (others: Workspace[], ...folderIds: string[]) =>
    fileProblems(chat.chatThread.contextItems, "a", { workspaces: [chat, ...others], folderIds });

  it("are judged each by its own folder", () => {
    expect(problems([folder("b", "there.md")], "a", "b")).toEqual({ "a:gone.md": "missing", "b:kept.md": "missing" });
  });

  it("are none while the folder is still being read", () => {
    expect(problems([{ ...folder("b"), scanState: "loading" }], "a", "b")).toEqual({ "a:gone.md": "missing" });
  });

  it("say so where the window does not show the folder", () => {
    expect(problems([folder("b", "there.md")], "a")).toMatchObject({ "b:there.md": "folderNotShown" });
  });

  it("judge an external file by the external list, and a spilled paste by nothing", () => {
    const thread = holding(folder("a"), ["a", "/scratch/paste.md"]).chatThread;
    const withListed = addFileContextItem(thread, "a", "/x/listed.md", "listed.md", "external");
    const items = addFileContextItem(withListed, "a", "/x/removed.md", "removed.md", "external").contextItems;
    const loose = { ...createLooseWorkspace(), files: [entry("/x/listed.md")] };
    expect(fileProblems(items, "a", { workspaces: [folder("a"), loose], folderIds: ["a"] })).toEqual({ "a:/x/removed.md": "missing" });
  });
});

describe("what happens to a file", () => {
  const into = (folderId: string) => (file: ChatFile) => (file.workspaceId === folderId ? { ...file, path: `Sub/${file.path}` } : file);
  const chats = () => [holding(folder("a"), ["a", "one.md"], ["b", "one.md"]), holding(folder("b"), ["b", "one.md"]), folder("c")];

  it("happens in every chat that holds it, and to none of that name elsewhere", () => {
    expect(removeFromChats(chats(), "b", (path) => path === "one.md").map(held)).toEqual([["a/one.md"], [], []]);
    expect(moveInChats(chats(), into("b")).map(held)).toEqual([["a/one.md", "b/Sub/one.md"], ["b/Sub/one.md"], []]);
  });

  it("leaves a chat without it as it was", () => {
    const before = chats();
    expect(moveInChats(before, into("b"))[2]).toBe(before[2]);
    expect(removeFromChats(before, "a", () => true)[1]).toBe(before[1]);
  });

  it("moves the passage a comment quoted with it", () => {
    const anchor = { prefix: "", selectedText: "x", suffix: "", range: { start: 0, end: 1 } };
    const comment = { id: "c1", filePath: "old.md", body: "", anchor, status: "open" } as never;
    const chat = { ...folder("a"), chatThread: setCommentsChatContext(folder("a").chatThread, "b", [comment]) };
    const [moved] = moveInChats([chat], () => ({ workspaceId: "c", path: "new.md" }));
    expect(moved.chatThread.contextItems).toMatchObject([
      { id: "c:new.md", kind: "file", path: "new.md", workspaceId: "c" },
      { kind: "comment", filePath: "new.md", path: "new.md", workspaceId: "c" },
    ]);
  });
});
