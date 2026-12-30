import { describe, expect, it, vi } from "vitest";

import { settleLooseFocus } from "./looseFocus";

describe("handing the editor back after a loose tab closes", () => {
  function get(focusedArea: string, looseActive: string | null) {
    return (() => ({
      focusedArea,
      workspaces: [{ kind: "loose", activeFilePath: looseActive }],
    })) as never;
  }

  it("returns focus to the workspace when the loose area empties", () => {
    // Otherwise the editor keeps pointing at a closed tab and renders nothing.
    const set = vi.fn();
    settleLooseFocus(set, get("loose", null));
    expect(set).toHaveBeenCalledWith({ focusedArea: "workspace" });
  });

  it("leaves focus alone while a loose file is still open", () => {
    const set = vi.fn();
    settleLooseFocus(set, get("loose", "/abs/other.md"));
    expect(set).not.toHaveBeenCalled();
  });

  it("does not steal focus from the workspace area", () => {
    // Closing a background loose tab must not yank the user out of the file
    // they are editing.
    const set = vi.fn();
    settleLooseFocus(set, get("workspace", null));
    expect(set).not.toHaveBeenCalled();
  });
});
