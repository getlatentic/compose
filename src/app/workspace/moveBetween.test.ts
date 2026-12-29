import { describe, expect, it } from "vitest";

import { moveBetween } from "./moveBetween";
import type { Workspace } from "./types";
import { createWorkspaceFromPath } from "./workspaces";

const buffer = (content: string) => ({ content, conflict: false, dirty: true });
const comment = (id: string, filePath: string) => ({ id, filePath, updatedAt: 1 }) as never;
const folder = (id: string, over: Partial<Workspace>): Workspace => ({ ...createWorkspaceFromPath(`/${id}`), id, scanState: "ready", ...over });
const entry = (relativePath: string) => ({ relativePath, lastModifiedMs: 1, sizeBytes: 1 });

const before = (): Workspace[] => [
  folder("a", {
    activeFilePath: "F/one.md",
    comments: [comment("c1", "F/one.md"), comment("c2", "FF.md")],
    fileContents: { "F/one.md": buffer("typed"), "FF.md": buffer("stays") },
    files: ["F/deep/two.md", "F/one.md", "FF.md"].map(entry),
    folders: ["F", "F/deep"],
    openFilePaths: ["FF.md", "F/one.md"],
  }),
  folder("b", { activeFilePath: "z.md", files: [entry("z.md")], folders: ["Kept"], openFilePaths: ["z.md"] }),
];
const move = { from: { workspaceId: "a", path: "F" }, to: { workspaceId: "b", path: "Kept/F" }, timestamp: 9 };

describe("a folder moved to another of the user's folders", () => {
  it("leaves nothing of itself, and the user in the next tab", () => {
    const [left] = moveBetween(before(), move, { shows: true, follows: true });
    expect(left.files.map((file) => file.relativePath)).toEqual(["FF.md"]);
    expect(left.folders).toEqual([]);
    expect(left).toMatchObject({ activeFilePath: "FF.md", openFilePaths: ["FF.md"], comments: [{ id: "c2" }] });
    expect(Object.keys(left.fileContents)).toEqual(["FF.md"]);
  });

  it("comes with its notes, tabs, comments and what is typed", () => {
    const [, came] = moveBetween(before(), move, { shows: true, follows: true });
    expect(came.files.map((file) => file.relativePath)).toEqual(["Kept/F/deep/two.md", "Kept/F/one.md", "z.md"]);
    expect(came.folders).toEqual(["Kept", "Kept/F", "Kept/F/deep"]);
    expect(came).toMatchObject({
      activeFilePath: "Kept/F/one.md",
      openFilePaths: ["z.md", "Kept/F/one.md"],
      comments: [{ id: "c1", filePath: "Kept/F/one.md", updatedAt: 9 }],
    });
    expect(came.fileContents["Kept/F/one.md"].content).toBe("typed");
  });

  it("leaves the user in the note they are in there", () => {
    const [, came] = moveBetween(before(), move, { shows: true, follows: false });
    expect(came).toMatchObject({ activeFilePath: "z.md", openFilePaths: ["z.md", "Kept/F/one.md"] });
  });

  it("opens no tab in a folder the window does not show", () => {
    const [, came] = moveBetween(before(), move, { shows: false, follows: false });
    expect(came).toMatchObject({ activeFilePath: "z.md", openFilePaths: ["z.md"], fileContents: {} });
    expect(came.files).toHaveLength(3);
  });
});
