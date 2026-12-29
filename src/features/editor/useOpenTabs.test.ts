import { describe, expect, it } from "vitest";

import { openWorkspaceFile } from "../../app/workspace/tabs";
import { createLooseWorkspace, createWorkspaceFromPath } from "../../app/workspace/workspaces";
import { openTabs } from "./useOpenTabs";

const folder = (id: string, ...paths: string[]) => paths.reduce(openWorkspaceFile, { ...createWorkspaceFromPath(`/${id}`), id });
const workspaces = [folder("Thesis", "a.md", "b.md"), folder("Reading", "a.md"), folder("Journal", "day.md"), openWorkspaceFile(createLooseWorkspace(), "/out.md")];
const shown = (...folderIds: string[]) => openTabs({ folderIds, workspaces }).map(({ path, folderName }) => (folderName ? `${folderName} › ${path}` : path));

describe("the open tabs", () => {
  it("are those of the window's folders, each naming its own, and then external files", () => {
    expect(shown("Reading", "Thesis")).toEqual(["Reading › a.md", "Thesis › a.md", "Thesis › b.md", "/out.md"]);
  });

  it("name no folder where the window shows one, and stay when the scan misses the file", () => {
    expect(shown("Thesis")).toEqual(["a.md", "b.md", "/out.md"]);
  });
});
