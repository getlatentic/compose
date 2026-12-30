// @vitest-environment jsdom
import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const showNativeMenu = vi.fn(async () => undefined);
let native = true;

vi.mock("../../lib/runtime/nativeMenu", () => ({
  canShowNativeMenu: () => native,
  showNativeMenu: (...args: unknown[]) => showNativeMenu(...(args as [])),
}));

import { ConfirmProvider } from "../dialogs/ConfirmProvider";
import { TextPromptProvider } from "../dialogs/TextPromptProvider";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { FileTree } from "./FileTree";

const files = [{ relativePath: "Plan.md", lastModifiedMs: 1, sizeBytes: 1 }];
const folders = ["Projects"];
const shown = [{ id: "w", name: "notes", path: "/notes", files, folders, scan: "done" as const }];

function renderTree(onRename = vi.fn()) {
  render(
    <ConfirmProvider>
      <TextPromptProvider>
        <FileTree activePath="" shown={shown} activeFolderId="w" onDelete={vi.fn()} onRename={onRename} onMoveFile={vi.fn()} onSelectFile={vi.fn()} />
      </TextPromptProvider>
    </ConfirmProvider>,
  );
  return onRename;
}

// jsdom lays nothing out, so the virtualised tree would measure itself as
// zero tall and draw no rows. Every element gets a window-sized box here.
const realRect = HTMLElement.prototype.getBoundingClientRect;
beforeEach(() => {
  HTMLElement.prototype.getBoundingClientRect = () => new DOMRect(0, 0, 300, 600);
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", { configurable: true, get: () => 600 });
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", { configurable: true, get: () => 300 });
});

afterEach(() => {
  HTMLElement.prototype.getBoundingClientRect = realRect;
  delete (HTMLElement.prototype as unknown as Record<string, unknown>).offsetHeight;
  delete (HTMLElement.prototype as unknown as Record<string, unknown>).offsetWidth;
  showNativeMenu.mockClear();
  native = true;
});

describe("the tree's right-click menu", () => {
  it("inside Compose is the system's own menu, and its choice acts on the row clicked", () => {
    const onRename = renderTree();
    fireEvent.contextMenu(screen.getByTitle("Plan.md").closest("div")!, { clientX: 40, clientY: 60 });

    expect(showNativeMenu).toHaveBeenCalledTimes(1);
    const [actions, at] = showNativeMenu.mock.calls[0] as unknown as [{ label: string; run: () => void; startsGroup?: boolean }[], { x: number; y: number }];
    expect(actions.map((action) => action.label)).toEqual(["Rename…", "Duplicate", "Copy path", "Reveal in Finder", "Delete"]);
    expect(actions[4].startsGroup).toBe(true);
    expect(at).toEqual({ x: 40, y: 60 });
    actions[0].run();
    expect(onRename).toHaveBeenCalledWith("Plan.md", "w");
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("on a folder offers Copy path, and copies the folder's path", () => {
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    renderTree();
    fireEvent.contextMenu(screen.getByTitle("Projects").closest("div")!, { clientX: 40, clientY: 60 });

    const [actions] = showNativeMenu.mock.calls[0] as unknown as [{ label: string; run: () => void }[]];
    expect(actions.map((action) => action.label)).toEqual([
      "New note here",
      "New folder here",
      "Duplicate",
      "Copy path",
      "Reveal in Finder",
      "Delete folder",
    ]);
    actions.find((action) => action.label === "Copy path")!.run();
    expect(writeText).toHaveBeenCalledWith("Projects");
  });

  it("outside Compose opens the HTML menu instead", async () => {
    native = false;
    renderTree();
    fireEvent.contextMenu(screen.getByTitle("Plan.md").closest("div")!, { clientX: 40, clientY: 60 });
    expect(showNativeMenu).not.toHaveBeenCalled();
    const menu = await screen.findByRole("menu");
    // The HTML menu lists the same rows as the native one.
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Rename…",
      "Duplicate",
      "Copy path",
      "Reveal in Finder",
      "Delete",
    ]);
  });
});

describe("Duplicate in the tree's right-click menu", () => {
  it.each([
    ["a note", "Plan.md"],
    ["a folder", "Projects"],
  ])("copies %s", (_name, title) => {
    const duplicatePath = vi.fn(async () => {});
    useWorkspaceStore.setState({ duplicatePath });
    renderTree();
    fireEvent.contextMenu(screen.getByTitle(title).closest("div")!, { clientX: 40, clientY: 60 });

    const [actions] = showNativeMenu.mock.calls[0] as unknown as [{ label: string; run: () => void }[]];
    actions.find((action) => action.label === "Duplicate")!.run();

    expect(duplicatePath).toHaveBeenCalledWith(title, "w");
  });
});
