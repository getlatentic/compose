// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

import { largeFileKey } from "../../app/store/internals";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { ActiveDocument } from "./ActiveDocument";

const before = useWorkspaceStore.getState();

afterEach(() => {
  cleanup();
  useWorkspaceStore.setState(before, true);
});

it("a file that is not UTF-8 says so in place of its text, and is read again on request", () => {
  const ensureActiveBuffer = vi.fn(() => Promise.resolve());
  const workspace = { ...before.workspaces[0], id: "ws", activeFilePath: "old.md", openFilePaths: ["old.md"], fileContents: {} };
  useWorkspaceStore.setState({
    workspaces: [workspace as never],
    activeWorkspaceId: "ws",
    focusedArea: "workspace",
    notUtf8Files: [largeFileKey("ws", "old.md")],
    ensureActiveBuffer,
  });
  render(<ActiveDocument />);
  expect(screen.getByRole("alert").textContent).toContain("isn't saved as UTF-8");
  expect(screen.queryByRole("textbox")).toBeNull();
  ensureActiveBuffer.mockClear();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(ensureActiveBuffer).toHaveBeenCalledOnce();
});
