import { expect, it } from "vitest";

import { largeFileKey } from "./internals";
import { selectActiveRefusals } from "./notUtf8";
import type { WorkspaceState } from "./types";

it("a new note under a refused note's name is an ordinary one", () => {
  const state = (fileContents: object) =>
    ({
      focusedArea: "workspace",
      activeWorkspaceId: "w",
      workspaces: [{ id: "w", kind: "directory", activeFilePath: "Welcome.md", fileContents }],
      notUtf8Files: { [largeFileKey("w", "Welcome.md")]: 1 },
    }) as unknown as WorkspaceState;
  expect(selectActiveRefusals(state({}))).toBe(1);
  expect(selectActiveRefusals(state({ "Welcome.md": { content: "" } }))).toBe(0);
});
