// @vitest-environment jsdom
/**
 * Moving in the tree is drag and drop: a note or a folder dropped on a folder
 * (or on a note, which means that note's folder) moves there. A folder is never
 * a drop target for itself or anything inside it. ⌘D duplicates the row last
 * clicked while the tree has focus.
 */
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useWorkspaceStore } from "../../app/workspaceStore";
import { ConfirmProvider } from "../dialogs/ConfirmProvider";
import { TextPromptProvider } from "../dialogs/TextPromptProvider";
import { FileTree } from "./FileTree";

const files = [
  { relativePath: "Inbox/Todo.md", lastModifiedMs: 1, sizeBytes: 1 },
  { relativePath: "Todo.md", lastModifiedMs: 1, sizeBytes: 1 },
  { relativePath: "Projects/Archive/Old.md", lastModifiedMs: 1, sizeBytes: 1 },
  { relativePath: "Projects/Plan.md", lastModifiedMs: 1, sizeBytes: 1 },
];
const folders = ["Inbox", "Projects", "Projects/Archive"];
const shown = [
  { id: "w", name: "notes", path: "/notes", files, folders, scan: "done" as const },
  { id: "r", name: "reading", path: "/reading", files: [{ relativePath: "Papers/Survey.md", lastModifiedMs: 1, sizeBytes: 1 }], folders: ["Papers"], scan: "done" as const },
];

const moveFolder = vi.fn(async () => {});
const moveBetweenFolders = vi.fn(async () => {});
const duplicatePath = vi.fn(async () => {});
const onMoveFile = vi.fn();

function renderTree() {
  render(
    <ConfirmProvider>
      <TextPromptProvider>
        <FileTree
          activePath="Projects/Archive/Old.md"
          shown={shown} activeFolderId="w"
          onDelete={vi.fn()}
          onRename={vi.fn()}
          onMoveFile={onMoveFile}
          onSelectFile={vi.fn()}
        />
      </TextPromptProvider>
    </ConfirmProvider>,
  );
}

const folderButton = (name: string) => screen.getByTitle(name).closest("[aria-expanded]") as HTMLElement;
const fileButton = (path: string) => screen.getByTitle(path);
const rowOf = (button: Element) => button.closest(".file-row-wrapper") as HTMLElement;
const tree = () => screen.getByRole("navigation", { name: "Files" });

const dataTransfer = () => ({
  setData: vi.fn(),
  getData: vi.fn(() => ""),
  setDragImage: vi.fn(),
  effectAllowed: "",
  dropEffect: "",
});

/** Drag `source` over `target` and drop it; whether the target took it. */
function dragOnto(source: Element, target: Element): boolean {
  const transfer = dataTransfer();
  fireEvent.dragStart(source, { dataTransfer: transfer });
  const accepted = !fireEvent.dragOver(target, { dataTransfer: transfer });
  fireEvent.drop(target, { dataTransfer: transfer });
  fireEvent.dragEnd(source, { dataTransfer: transfer });
  return accepted;
}

const realRect = HTMLElement.prototype.getBoundingClientRect;
beforeEach(() => {
  moveFolder.mockClear();
  moveBetweenFolders.mockClear();
  duplicatePath.mockClear();
  onMoveFile.mockClear();
  useWorkspaceStore.setState({ newNoteDir: "", moveFolder, moveBetweenFolders, duplicatePath });
  HTMLElement.prototype.getBoundingClientRect = () => new DOMRect(0, 0, 300, 600);
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", { configurable: true, get: () => 600 });
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", { configurable: true, get: () => 300 });
});

afterEach(() => {
  HTMLElement.prototype.getBoundingClientRect = realRect;
  delete (HTMLElement.prototype as unknown as Record<string, unknown>).offsetHeight;
  delete (HTMLElement.prototype as unknown as Record<string, unknown>).offsetWidth;
});

describe("dragging a folder", () => {
  it("onto another folder moves it there", () => {
    renderTree();
    expect(dragOnto(folderButton("Archive"), rowOf(folderButton("Inbox")))).toBe(true);
    expect(moveFolder).toHaveBeenCalledWith("Projects/Archive", "Inbox", "w");
  });

  it("onto a note at the top moves it to the top", () => {
    renderTree();
    expect(dragOnto(folderButton("Archive"), rowOf(fileButton("Todo.md")))).toBe(true);
    expect(moveFolder).toHaveBeenCalledWith("Projects/Archive", "", "w");
  });

  it.each([
    ["itself", () => rowOf(folderButton("Projects"))],
    ["a folder inside it", () => rowOf(folderButton("Archive"))],
    ["a note inside it", () => rowOf(fileButton("Projects/Plan.md"))],
    ["a note deeper inside it", () => rowOf(fileButton("Projects/Archive/Old.md"))],
  ])("is not taken by %s", (_where, target) => {
    renderTree();
    expect(dragOnto(folderButton("Projects"), target())).toBe(false);
    expect(moveFolder).not.toHaveBeenCalled();
  });

  it("is not taken by the folder it is already in", () => {
    renderTree();
    expect(dragOnto(folderButton("Archive"), rowOf(folderButton("Projects")))).toBe(false);
    expect(moveFolder).not.toHaveBeenCalled();
  });
});

describe("dragging a note", () => {
  it("onto a folder still moves the note", () => {
    renderTree();
    expect(dragOnto(fileButton("Projects/Plan.md"), rowOf(folderButton("Inbox")))).toBe(true);
    expect(onMoveFile).toHaveBeenCalledWith("Projects/Plan.md", "Inbox", "w");
    expect(moveFolder).not.toHaveBeenCalled();
  });
});

describe("dragging to another folder of the window", () => {
  it("moves the note there", () => {
    renderTree();
    expect(dragOnto(fileButton("Projects/Plan.md"), rowOf(folderButton("Papers")))).toBe(true);
    expect(moveBetweenFolders).toHaveBeenCalledWith({ workspaceId: "w", path: "Projects/Plan.md" }, { workspaceId: "r", path: "Papers/Plan.md" });
    expect(onMoveFile).not.toHaveBeenCalled();
  });

  it("moves a folder there, to the top from its name", () => {
    renderTree();
    const name = screen.getByRole("button", { name: "reading" });
    expect(dragOnto(folderButton("Archive"), rowOf(name) ?? name)).toBe(true);
    expect(moveBetweenFolders).toHaveBeenCalledWith({ workspaceId: "w", path: "Projects/Archive" }, { workspaceId: "r", path: "Archive" });
    expect(moveFolder).not.toHaveBeenCalled();
  });
});

describe("⌘D in the tree", () => {
  it("duplicates the note last clicked", () => {
    renderTree();
    fireEvent.click(fileButton("Todo.md"));
    fireEvent.keyDown(tree(), { key: "d", metaKey: true });
    expect(duplicatePath).toHaveBeenCalledWith("Todo.md", "w");
  });

  it("duplicates the folder last clicked", () => {
    renderTree();
    fireEvent.click(folderButton("Inbox"));
    fireEvent.keyDown(tree(), { key: "d", metaKey: true });
    expect(duplicatePath).toHaveBeenCalledWith("Inbox", "w");
  });

  it("does nothing before a row is clicked, or with other modifiers", () => {
    renderTree();
    fireEvent.keyDown(tree(), { key: "d", metaKey: true });
    fireEvent.click(fileButton("Todo.md"));
    fireEvent.keyDown(tree(), { key: "d", metaKey: true, shiftKey: true });
    fireEvent.keyDown(tree(), { key: "d" });
    expect(duplicatePath).not.toHaveBeenCalled();
  });

  it("lets the tree take focus from a click", () => {
    renderTree();
    expect(tree().getAttribute("tabindex")).toBe("-1");
  });
});
