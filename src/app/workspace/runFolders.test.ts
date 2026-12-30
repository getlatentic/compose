import { describe, expect, it } from "vitest";

import { addFileContextItem } from "./chatContext";
import { contextInRun, nameInRun, planRun, withFolders } from "./runFolders";
import { createWorkspaceFromPath } from "./workspaces";

const folder = (id: string, name: string) => ({ ...createWorkspaceFromPath(`/${id}`), id, name });
const workspaces = [folder("a", "Notes"), folder("b", "notes"), folder("c", "../x:y")];
const showing = (...folderIds: string[]) => ({ folderIds, workspaces });

describe("a run over the folder of the chat alone", () => {
  it("is guarded as the settings ask, and names notes by their path", () => {
    const { folders, ...rest } = planRun(showing("a"), "snapshot");
    expect(rest).toEqual({ editGuard: "snapshot", landing: "inPlace" });
    expect(nameInRun(folders, "a", { workspaceId: "a", path: "one.md" })).toBe("one.md");
    expect(nameInRun(folders, "a", { workspaceId: "b", path: "one.md" })).toBeNull();
    expect(withFolders("Hi", folders)).toBe("Hi");
  });
});

describe("a run over several folders", () => {
  const { folders } = planRun(showing("a", "b", "c"), "clone");

  it("calls each by a name of its own that one folder on disk can have", () => {
    expect(folders).toEqual([
      { workspaceId: "a", name: "Notes" },
      { workspaceId: "b", name: "notes 2" },
      { workspaceId: "c", name: "-x-y" },
    ]);
  });

  it("works on copies, whatever becomes of the changes", () => {
    const landing = (asked: "none" | "snapshot" | "clone") => planRun(showing("a", "b"), asked);
    expect(landing("clone")).toMatchObject({ editGuard: "clone", landing: "proposed" });
    expect(landing("snapshot")).toMatchObject({ editGuard: "clone", landing: "applied" });
    expect(landing("none")).toMatchObject({ editGuard: "clone", landing: "none" });
  });

  it("names the attached notes by their folder, and leaves out one it does not reach", () => {
    const start = workspaces[0].chatThread;
    const held = [["b", "one.md"], ["gone", "two.md"], ["a", "/scratch/paste.md"]].reduce(
      (thread, [id, path]) => addFileContextItem(thread, id, path, path),
      start,
    );
    expect(contextInRun(held.contextItems, folders, "a").map((item) => item.path)).toEqual(["notes 2/one.md", "/scratch/paste.md"]);
  });

  it("tells the agent how the folders are laid out", () => {
    expect(withFolders("Hi", folders)).toContain("`Notes`, `notes 2`, `-x-y`");
  });
});
