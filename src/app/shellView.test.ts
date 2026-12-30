import { describe, expect, it } from "vitest";
import { shellView } from "./shellView";
import { createLooseWorkspace, createWorkspaceFromPath } from "./workspace/workspaces";

const folder = createWorkspaceFromPath("/notes");
const loose = createLooseWorkspace();
const shown = { activeWorkspaceId: folder.id, focusedArea: "workspace", workspaces: [folder, loose] } as const;
const view = (change: Partial<Parameters<typeof shellView>[0]>) => shellView({ ...shown, workspaces: [folder, loose], ...change });

describe("what a window shows", () => {
  it("is its folder", () => expect(view({})).toBe("panes"));
  it("is the list of folders when it has none", () => expect(view({ activeWorkspaceId: null })).toBe("chooseFolder"));
  it("is the list of folders when its folder is gone", () => expect(view({ activeWorkspaceId: "gone" })).toBe("chooseFolder"));
  it("is the welcome when there is no folder at all", () => expect(view({ activeWorkspaceId: null, workspaces: [loose] })).toBe("welcome"));
  it("is a file from outside every folder, with or without one", () => {
    expect(view({ focusedArea: "loose" })).toBe("panes");
    expect(view({ focusedArea: "loose", activeWorkspaceId: null, workspaces: [loose] })).toBe("panes");
  });
});
