import { describe, expect, it } from "vitest";

import { addFileContextItem } from "./chatContext";
import { addWorkspaceComment } from "./comments";
import { applyFileBuffer, markBufferDirty } from "./files";
import { movedPath, moveWorkspacePaths } from "./movePaths";
import { createWorkspaceFromPath } from "./workspaces";

const entry = (relativePath: string) => ({ relativePath, lastModifiedMs: 1, sizeBytes: 1 });

function workspace() {
  let ws = {
    ...createWorkspaceFromPath("/tmp/notes"),
    id: "ws",
    files: [entry("A.md"), entry("AB/three.md"), entry("Projects/deep/two.md"), entry("Projects/one.md")],
    folders: ["AB", "Archive", "Projects", "Projects/deep"],
    openFilePaths: ["Projects/one.md", "A.md"],
    activeFilePath: "Projects/one.md",
  };
  ws = applyFileBuffer(ws, "Projects/one.md", { content: "# One", lastModifiedMs: 1 });
  ws = markBufferDirty(ws, "Projects/one.md", "# One, edited");
  ws = addWorkspaceComment(ws, {
    body: "Check this",
    filePath: "Projects/one.md",
    range: { start: 2, end: 5 },
    selectedText: "One",
    timestamp: 1,
  });
  return { ...ws, chatThread: addFileContextItem(ws.chatThread, "ws", "Projects/deep/two.md", "two.md") };
}

describe("movedPath", () => {
  it.each([
    ["Projects", "Archive/Projects"],
    ["Projects/one.md", "Archive/Projects/one.md"],
    ["Projects/deep/two.md", "Archive/Projects/deep/two.md"],
    ["ProjectsX/one.md", "ProjectsX/one.md"],
    ["A.md", "A.md"],
  ])("%s → %s", (path, moved) => {
    expect(movedPath(path, "Projects", "Archive/Projects")).toBe(moved);
  });
});

describe("moving a folder in a workspace", () => {
  const moved = moveWorkspacePaths(workspace(), "Projects", "Archive/Projects", 2);

  it("moves its notes and folders in the tree, and nothing else", () => {
    expect(moved.files.map((file) => file.relativePath)).toEqual([
      "A.md",
      "AB/three.md",
      "Archive/Projects/deep/two.md",
      "Archive/Projects/one.md",
    ]);
    expect(moved.folders).toEqual(["AB", "Archive", "Archive/Projects", "Archive/Projects/deep"]);
  });

  it("keeps open tabs and their unsaved text", () => {
    expect(moved.openFilePaths).toEqual(["Archive/Projects/one.md", "A.md"]);
    expect(moved.activeFilePath).toBe("Archive/Projects/one.md");
    expect(moved.fileContents["Archive/Projects/one.md"]?.content).toBe("# One, edited");
    expect(moved.fileContents["Projects/one.md"]).toBeUndefined();
  });

  it("keeps comments and chat context on the moved notes", () => {
    expect(moved.comments.map((comment) => comment.filePath)).toEqual(["Archive/Projects/one.md"]);
    expect(moved.chatThread.contextItems.map((item) => item.path)).toEqual(["Archive/Projects/deep/two.md"]);
  });
});

describe("renaming a note in a workspace", () => {
  it("moves only that note", () => {
    const moved = moveWorkspacePaths(workspace(), "Projects/one.md", "Projects/uno.md", 2);
    expect(moved.files.map((file) => file.relativePath)).toEqual([
      "A.md",
      "AB/three.md",
      "Projects/deep/two.md",
      "Projects/uno.md",
    ]);
    expect(moved.folders).toEqual(["AB", "Archive", "Projects", "Projects/deep"]);
    expect(moved.activeFilePath).toBe("Projects/uno.md");
    expect(moved.comments[0]?.filePath).toBe("Projects/uno.md");
  });
});
