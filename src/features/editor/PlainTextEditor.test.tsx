// @vitest-environment jsdom
import { EditorView, runScopeHandlers } from "@codemirror/view";
import { render } from "@testing-library/react";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { OpenNote } from "../../lib/documents/openNote";
import { app } from "../../testing/appForTests";
import { settled, stubLayout } from "../../testing/openNotesForTests";
import { PlainTextEditor } from "./PlainTextEditor";

beforeAll(stubLayout);
beforeEach(() => app.reset());

async function open(text: string): Promise<OpenNote> {
  app.files.set("/n.txt", text);
  return new OpenNote(await app.openNote({ kind: "external", path: "/n.txt" }), vi.fn(), vi.fn());
}

function viewIn(container: HTMLElement): EditorView {
  const content = container.querySelector(".cm-content");
  const view = content ? EditorView.findFromDOM(content as HTMLElement) : null;
  if (!view) throw new Error("no editor mounted");
  return view;
}

function press(view: EditorView, key: string, modifiers: { metaKey?: boolean; ctrlKey?: boolean } = {}) {
  return runScopeHandlers(view, new KeyboardEvent("keydown", { key, ...modifiers }), "editor");
}

describe("the plain-text editor", () => {
  it("types in the live copy", async () => {
    const { document } = await open("milk");
    const { container } = render(<PlainTextEditor document={document} text="" />);
    viewIn(container).dispatch({ changes: { from: 4, insert: "\neggs" }, userEvent: "input.type" });
    await settled();
    expect(app.live("/n.txt")).toBe("milk\neggs");
  });

  it("shows what another program writes, with the caret where it was", async () => {
    const { document } = await open("milk");
    const { container } = render(<PlainTextEditor document={document} text="" />);
    app.changeOnDisk("/n.txt", "milk\nbread");
    await settled();
    expect(viewIn(container).state.doc.toString()).toBe("milk\nbread");
  });

  it("takes typing in the text as written, and goes on in the live copy where the caret was", async () => {
    const text = "---\ntitle: x\n---\n**not bold**\n";
    const onChange = vi.fn();
    const { container, rerender } = render(<PlainTextEditor text={text} filePath="/n.txt" onChange={onChange} />);
    const painted = viewIn(container);
    expect(painted.state.doc.toString()).toBe(text);
    painted.focus();
    painted.dispatch({ changes: { from: 0, insert: "ab" }, selection: { anchor: 2 }, userEvent: "input.type" });
    expect(onChange).toHaveBeenLastCalledWith(`ab${text}`);

    const { document } = await open(`ab${text}`);
    rerender(<PlainTextEditor document={document} text={text} filePath="/n.txt" onChange={onChange} />);
    const view = viewIn(container);
    expect(container.querySelectorAll(".cm-editor")).toHaveLength(1);
    expect(view.state.selection.main.head).toBe(2);
    expect(view.hasFocus).toBe(true);
  });

  it("keeps its undo when the file is shown again", async () => {
    const { document } = await open("milk");
    const first = render(<PlainTextEditor document={document} text="" />);
    viewIn(first.container).dispatch({ changes: { from: 4, insert: "!" }, userEvent: "input.type" });
    first.unmount();
    const { container } = render(<PlainTextEditor document={document} text="" />);
    expect(viewIn(container).state.doc.toString()).toBe("milk!");
    expect(press(viewIn(container), "z", { ctrlKey: true })).toBe(true);
    expect(viewIn(container).state.doc.toString()).toBe("milk");
  });

  it("has no Markdown shortcuts", async () => {
    const { document } = await open("word");
    const view = viewIn(render(<PlainTextEditor document={document} text="" />).container);
    view.dispatch({ selection: { anchor: 0, head: 4 } });
    expect(press(view, "b", { metaKey: true })).toBe(false);
    expect(press(view, "b", { ctrlKey: true })).toBe(false);
    expect(view.state.doc.toString()).toBe("word");
  });

  it("types a tab character on Tab", async () => {
    const { document } = await open("a");
    const view = viewIn(render(<PlainTextEditor document={document} text="" />).container);
    view.dispatch({ selection: { anchor: 1 } });
    expect(press(view, "Tab")).toBe(true);
    expect(view.state.doc.toString()).toBe("a\t");
  });

  it("says it can flush while it is there", () => {
    const onFlushReady = vi.fn();
    const { unmount } = render(<PlainTextEditor text="" onFlushReady={onFlushReady} />);
    expect(onFlushReady).toHaveBeenLastCalledWith(expect.any(Function));
    unmount();
    expect(onFlushReady).toHaveBeenLastCalledWith(null);
  });
});
