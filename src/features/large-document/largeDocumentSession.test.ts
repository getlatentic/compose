// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { OpenedPagedFile } from "../../lib/ipc/pagedClient";
import { saveLargeDocuments } from "../../lib/editor/largeDocumentSaves";
import { TextOutdatedError } from "../../lib/workspace/fileErrors";
import { openLargeDocument, type LargeDocumentState } from "./largeDocumentSession";

/** What happened, in order: the calls on the file and on the view. */
let log: string[] = [];
let changedOnDisk = false;
/** What the backend says to a reload that keeps unsaved edits. */
let reloads = true;
/** Whether the file on disk has the edits of every window. */
let isSaved = true;
let refreshing = Promise.resolve();
let changeElsewhere = (): void => {};
let views: { onEditFailed?: (error: unknown) => void; onEdit?: () => void; onMove?: (byte: number) => void; startAt?: number }[] = [];

vi.mock("../../lib/ipc/pagedClient", () => ({
  openPagedFile: async (_file: unknown, onChangedElsewhere: () => void): Promise<OpenedPagedFile> => {
    changeElsewhere = onChangedElsewhere;
    log.push("open");
    return {
      source: { size: 3_000_000, window: vi.fn(), windowFrom: vi.fn(), windowBefore: vi.fn() },
      isSaved: () => isSaved,
      refresh: async () => {
        log.push("refresh");
        await refreshing;
      },
      save: async (overChanges) => void log.push(overChanges ? "save over" : "save"),
      changedOnDisk: async () => changedOnDisk,
      reload: async (discard = false) => {
        log.push(discard ? "reload, dropping edits" : "reload");
        return discard || reloads;
      },
      close: async () => void log.push("close"),
    };
  },
}));

vi.mock("@latentic/live-markdown", () => ({
  createPagedMarkdownView: (_parent: HTMLElement, _source: unknown, options: (typeof views)[number]) => {
    views.push(options);
    return { sent: async () => void log.push("sent"), destroy: () => void log.push("destroy"), jumpTo: async () => {} };
  },
}));

const settled = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0));

function opened(path = "Big.md") {
  const states: LargeDocumentState[] = [];
  const session = openLargeDocument(document.createElement("div"), { kind: "workspace", workspaceId: "workspace", relativePath: path }, {}, (state) => states.push(state));
  const last = (): string => {
    const state = states[states.length - 1];
    return state.status === "open" ? state.save.status : state.status;
  };
  return { session, last };
}

beforeEach(() => {
  log = [];
  views = [];
  changedOnDisk = false;
  reloads = true;
  isSaved = true;
  refreshing = Promise.resolve();
});

describe("a large file on screen", () => {
  it("opens, and with no edits closes without a write", async () => {
    const { session, last } = opened();
    await settled();
    expect(last()).toBe("saved");
    session.dispose();
    await settled();
    expect(log).toEqual(["open", "sent", "destroy", "close"]);
  });

  it("sends its edits, leaves the screen, and only then writes and closes", async () => {
    const { session } = opened();
    await settled();
    views[0].onEdit?.();
    session.dispose();
    await settled();
    expect(log).toEqual(["open", "sent", "destroy", "sent", "save", "close"]);
  });

  it("is saved with the rest when the app closes", async () => {
    const { session } = opened();
    await settled();
    views[0].onEdit?.();
    await saveLargeDocuments();
    expect(log).toEqual(["open", "sent", "save"]);
    session.dispose();
    await settled();
    await saveLargeDocuments();
    expect(log.filter((entry) => entry === "save")).toHaveLength(1);
  });

  it("is never shown when its screen left before it opened", async () => {
    const { session } = opened();
    session.dispose();
    await settled();
    expect(log).toEqual([]);
    expect(views).toHaveLength(0);
  });

  it("shows the file again when another program changed it and there are no edits", async () => {
    const { session, last } = opened();
    await settled();
    changedOnDisk = true;
    session.diskMayHaveChanged();
    await settled();
    expect(log).toEqual(["open", "reload", "sent", "destroy", "refresh"]);
    expect(last()).toBe("saved");
  });

  it("asks the user when another program changed it and there are edits", async () => {
    const { session, last } = opened();
    await settled();
    views[0].onEdit?.();
    changedOnDisk = true;
    session.diskMayHaveChanged();
    await settled();
    expect(last()).toBe("conflict");
    expect(log).toEqual(["open"]);
    session.keepMine();
    await settled();
    expect(log).toEqual(["open", "sent", "save over"]);
    expect(last()).toBe("saved");
  });

  it("drops the edits and shows the file on disk when the user takes that version", async () => {
    const { session, last } = opened();
    await settled();
    views[0].onEdit?.();
    session.reload();
    await settled();
    expect(log).toEqual(["open", "reload, dropping edits", "sent", "destroy", "refresh"]);
    expect(last()).toBe("saved");
  });

  it("opens again at the place it was left at, and another file at its own", async () => {
    const first = opened("Scrolled.md");
    await settled();
    expect(views[0].startAt).toBeUndefined();
    views[0].onMove?.(123_456);
    first.session.dispose();
    await settled();
    opened("Scrolled.md");
    opened("Other.md");
    await settled();
    expect(views.slice(1).map((view) => view.startAt)).toEqual([123_456, undefined]);
  });

  it("is read again, at its place, once another window stops changing it", async () => {
    const { last } = opened("Shared.md");
    await settled();
    views[0].onMove?.(5000);
    vi.useFakeTimers();
    changeElsewhere();
    await vi.advanceTimersByTimeAsync(200);
    changeElsewhere();
    await vi.advanceTimersByTimeAsync(200);
    expect(log).toEqual(["open"]);
    await vi.advanceTimersByTimeAsync(100);
    vi.useRealTimers();
    expect(log).toEqual(["open", "sent", "destroy", "refresh"]);
    expect(views[1].startAt).toBe(5000);
    expect(last()).toBe("saved");
  });

  it("is read again, and says so, when an edit came after another window's", async () => {
    const { last } = opened();
    await settled();
    views[0].onEditFailed?.(new TextOutdatedError());
    await settled();
    expect(log).toEqual(["open", "sent", "destroy", "refresh"]);
    expect(views).toHaveLength(2);
    expect(last()).toBe("failed");
  });

  it("is read again once for all the letters refused", async () => {
    const { last } = opened();
    await settled();
    for (let letter = 0; letter < 3; letter += 1) views[0].onEditFailed?.(new TextOutdatedError());
    await settled();
    expect(views).toHaveLength(2);
    expect(last()).toBe("failed");
  });

  it("says the text is not saved while another window's edits are not", async () => {
    isSaved = false;
    const { last } = opened();
    await settled();
    expect(last()).toBe("edited");
  });

  it("goes on asking which text to keep when another window changes the text", async () => {
    const { session, last } = opened();
    await settled();
    views[0].onEdit?.();
    changedOnDisk = true;
    session.diskMayHaveChanged();
    await settled();
    isSaved = false;
    views[0].onEditFailed?.(new TextOutdatedError());
    await settled();
    expect(last()).toBe("conflict");
    // The other window kept its text, and typed more since.
    changedOnDisk = false;
    changeElsewhere();
    await new Promise((resolve) => setTimeout(resolve, 350));
    expect(last()).toBe("edited");
  });

  it("is not drawn again when it left the screen as it was read again", async () => {
    const { session } = opened();
    await settled();
    let refreshed = (): void => {};
    refreshing = new Promise((resolve) => (refreshed = resolve));
    views[0].onEditFailed?.(new TextOutdatedError());
    await settled();
    session.dispose();
    refreshed();
    await settled();
    expect(views).toHaveLength(1);
    expect(log.slice(-1)).toEqual(["close"]);
  });

  it("stays as it is while another window has edits the file on disk lacks", async () => {
    const { session } = opened();
    await settled();
    changedOnDisk = true;
    reloads = false;
    session.diskMayHaveChanged();
    await settled();
    expect(log).toEqual(["open", "reload"]);
  });
});
