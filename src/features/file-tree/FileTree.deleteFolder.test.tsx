// @vitest-environment jsdom
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const showNativeMenu = vi.fn(async () => undefined);
const countOtherFiles = vi.fn(async (..._args: unknown[]) => 0);

vi.mock("../../lib/runtime/nativeMenu", () => ({
  canShowNativeMenu: () => true,
  showNativeMenu: (...args: unknown[]) => showNativeMenu(...(args as [])),
}));
vi.mock("../../lib/ipc/filesClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../lib/ipc/filesClient")>()),
  countOtherFiles: (...args: unknown[]) => countOtherFiles(...args),
}));

import { ConfirmProvider } from "../dialogs/ConfirmProvider";
import { TextPromptProvider } from "../dialogs/TextPromptProvider";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { FileTree } from "./FileTree";

const files = [{ relativePath: "Projects/plan.md", lastModifiedMs: 1, sizeBytes: 1 }];
const folders = ["Projects"];
const shown = [{ id: "w", name: "notes", path: "/notes", files, folders, scan: "done" as const }];

// Carbon's Modal observes its size via ResizeObserver, which jsdom lacks.
class StubResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

const realRect = HTMLElement.prototype.getBoundingClientRect;
beforeEach(() => {
  vi.stubGlobal("ResizeObserver", StubResizeObserver);
  HTMLElement.prototype.getBoundingClientRect = () => new DOMRect(0, 0, 300, 600);
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", { configurable: true, get: () => 600 });
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", { configurable: true, get: () => 300 });
  useWorkspaceStore.setState({
    workspaces: [{ id: "w", files, fileContents: {} }] as never,
    activeWorkspaceId: "w",
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
  HTMLElement.prototype.getBoundingClientRect = realRect;
  delete (HTMLElement.prototype as unknown as Record<string, unknown>).offsetHeight;
  delete (HTMLElement.prototype as unknown as Record<string, unknown>).offsetWidth;
  showNativeMenu.mockClear();
  countOtherFiles.mockReset();
});

async function chooseDeleteFolder() {
  render(
    <ConfirmProvider>
      <TextPromptProvider>
        <FileTree activePath="" shown={shown} activeFolderId="w" onDelete={vi.fn()} onRename={vi.fn()} onMoveFile={vi.fn()} onSelectFile={vi.fn()} />
      </TextPromptProvider>
    </ConfirmProvider>,
  );
  fireEvent.contextMenu(screen.getByTitle("Projects").closest("div")!, { clientX: 40, clientY: 60 });
  const [actions] = showNativeMenu.mock.calls[0] as unknown as [{ label: string; run: () => void }[]];
  actions.find((action) => action.label === "Delete folder")!.run();
}

describe("deleting a folder from the tree", () => {
  it("asks about the notes alone when the folder holds nothing else", async () => {
    countOtherFiles.mockResolvedValue(0);
    await chooseDeleteFolder();
    expect(await screen.findByText('Delete "Projects" and its 1 note? They move to trash.')).toBeTruthy();
    expect(countOtherFiles).toHaveBeenCalledWith("w", "Projects");
  });

  it("warns about the files that are not notes", async () => {
    countOtherFiles.mockResolvedValue(2);
    await chooseDeleteFolder();
    expect(
      await screen.findByText('Delete "Projects" with its 1 note and 2 other files, such as images and PDFs? They move to trash.'),
    ).toBeTruthy();
  });
});
