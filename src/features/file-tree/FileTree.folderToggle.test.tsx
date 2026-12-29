// @vitest-environment jsdom
/**
 * One click on a folder opens or closes it. Clicking a folder also makes it
 * the folder a new note goes in, and the tree reveals that folder; the reveal
 * opens the folders around it, never the folder itself, or the click that
 * closed an open folder would open it again.
 */
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useWorkspaceStore } from "../../app/workspaceStore";
import { ConfirmProvider } from "../dialogs/ConfirmProvider";
import { TextPromptProvider } from "../dialogs/TextPromptProvider";
import { FileTree } from "./FileTree";

const files = [
  { relativePath: "Projects/Plan.md", lastModifiedMs: 1, sizeBytes: 1 },
  { relativePath: "Projects/Archive/Old.md", lastModifiedMs: 1, sizeBytes: 1 },
];
const folders = ["Projects", "Projects/Archive"];
const shown = [{ id: "w", name: "notes", path: "/notes", files, folders, scan: "done" as const }];

function renderTree(activePath: string) {
  render(
    <ConfirmProvider>
      <TextPromptProvider>
        <FileTree activePath={activePath} shown={shown} activeFolderId="w" onDelete={vi.fn()} onRename={vi.fn()} onMoveFile={vi.fn()} onSelectFile={vi.fn()} />
      </TextPromptProvider>
    </ConfirmProvider>,
  );
}

const folderButton = (name: string) => screen.getByTitle(name).closest("[aria-expanded]")!;

// jsdom lays nothing out, so the virtualised tree would measure itself as
// zero tall and draw no rows. Every element gets a window-sized box here.
const realRect = HTMLElement.prototype.getBoundingClientRect;
beforeEach(() => {
  useWorkspaceStore.setState({ newNoteDir: "", activeWorkspaceId: "w" });
  HTMLElement.prototype.getBoundingClientRect = () => new DOMRect(0, 0, 300, 600);
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", { configurable: true, get: () => 600 });
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", { configurable: true, get: () => 300 });
});

afterEach(() => {
  HTMLElement.prototype.getBoundingClientRect = realRect;
  delete (HTMLElement.prototype as unknown as Record<string, unknown>).offsetHeight;
  delete (HTMLElement.prototype as unknown as Record<string, unknown>).offsetWidth;
});

describe("a folder click", () => {
  it("closes an open folder that is not the new-note folder", () => {
    // Open because the open note is inside it; the new-note folder is the root.
    renderTree("Projects/Plan.md");
    expect(folderButton("Projects").getAttribute("aria-expanded")).toBe("true");

    fireEvent.click(folderButton("Projects"));

    expect(folderButton("Projects").getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByTitle("Projects/Plan.md")).toBeNull();
    expect(useWorkspaceStore.getState().newNoteDir).toBe("Projects");
  });

  it("opens a closed folder, and the next click closes it", () => {
    renderTree("");
    fireEvent.click(folderButton("Projects"));
    expect(folderButton("Projects").getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(folderButton("Projects"));
    expect(folderButton("Projects").getAttribute("aria-expanded")).toBe("false");
  });

  it("a nested folder set as the new-note folder shows, with its parent open and itself closed", () => {
    renderTree("");
    act(() => useWorkspaceStore.setState({ newNoteDir: "Projects/Archive" }));
    expect(folderButton("Projects").getAttribute("aria-expanded")).toBe("true");
    expect(folderButton("Archive").getAttribute("aria-expanded")).toBe("false");
  });
});
