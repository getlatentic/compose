// @vitest-environment jsdom
import { act, cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { useUiStore } from "../../app/store/uiStore";
import { applyFileBuffer } from "../../app/workspace/files";
import { openWorkspaceFile } from "../../app/workspace/tabs";
import { createWorkspaceFromPath } from "../../app/workspace/workspaces";
import { useWorkspaceStore } from "../../app/workspaceStore";
import * as reviewBridge from "../review/reviewBridge";
import { LinkInsertProvider } from "../dialogs/LinkInsertProvider";
import { TextPromptProvider } from "../dialogs/TextPromptProvider";
import { DocumentEditor } from "./DocumentEditor";

function showNote(path: string, content: string) {
  const workspace = openWorkspaceFile(
    applyFileBuffer(
      { ...createWorkspaceFromPath("/tmp/notes"), id: "ws", scanState: "ready", files: [{ relativePath: path, lastModifiedMs: 1, sizeBytes: 1 }] },
      path,
      { content, lastModifiedMs: 1 },
    ),
    path,
  );
  useWorkspaceStore.setState({ workspaces: [workspace], activeWorkspaceId: "ws", focusedArea: "workspace", navHistory: [], navIndex: -1, newNoteDir: "" });
}

async function renderEditor() {
  const view = render(
    <TextPromptProvider>
      <LinkInsertProvider>
        <DocumentEditor />
      </LinkInsertProvider>
    </TextPromptProvider>,
  );
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 50));
  });
  return view;
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("DocumentEditor", () => {
  it("shows a markdown note in the markdown editor, with its formatting toolbar", async () => {
    useUiStore.setState({ editorMode: "wysiwyg", focusMode: false });
    showNote("a.md", "# Hello\n");
    const { container } = await renderEditor();
    expect(container.querySelector(".plain-text-editor")).toBeNull();
    expect(container.querySelector(".cm-content")).not.toBeNull();
    expect(container.querySelector("button[aria-label='Bold'], [title^='Bold']")).not.toBeNull();
  });

  it("shows a .txt note in the plain-text editor, without formatting buttons", async () => {
    useUiStore.setState({ editorMode: "wysiwyg", focusMode: false });
    showNote("a.txt", "plain\n");
    const { container } = await renderEditor();
    expect(container.querySelector(".plain-text-editor")).not.toBeNull();
    expect(container.querySelector("button[aria-label='Bold'], [title^='Bold']")).toBeNull();
  });

  it("leaves the formatting toolbar out in focus mode", async () => {
    useUiStore.setState({ editorMode: "wysiwyg", focusMode: true });
    showNote("a.md", "# Hello\n");
    const { container } = await renderEditor();
    expect(container.querySelector("button[aria-label='Bold'], [title^='Bold']")).toBeNull();
  });

  it("clears the review margin when a markdown note gives way to a .txt note", async () => {
    useUiStore.setState({ editorMode: "wysiwyg", focusMode: false });
    showNote("a.md", "# Hello\n");
    const setReviewInputs = vi.spyOn(reviewBridge, "setReviewInputs");
    const { rerender } = await renderEditor();
    setReviewInputs.mockClear();
    act(() => showNote("a.txt", "plain\n"));
    rerender(
      <TextPromptProvider>
        <LinkInsertProvider>
          <DocumentEditor />
        </LinkInsertProvider>
      </TextPromptProvider>,
    );
    expect(setReviewInputs).toHaveBeenCalledWith([], []);
  });
});
