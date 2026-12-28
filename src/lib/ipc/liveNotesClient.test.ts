// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

const calls: string[] = [];
let tell: (payload: unknown) => void = () => {};
let answer: (command: string) => Promise<unknown> = async () => undefined;

vi.mock("../runtime/desktopRuntime", () => ({ isTauriRuntime: () => true }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn((command: string) => {
    calls.push(command);
    return answer(command);
  }),
}));
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    listen: async (event: string, hear: (message: { payload: unknown }) => void) => {
      calls.push(`listen ${event}`);
      tell = (payload) => hear({ payload });
      return () => {};
    },
  }),
}));

const FILE = { kind: "workspace", workspaceId: "w", relativePath: "a.md" } as const;
const CLEAN = { isUnsaved: false, isAsking: false, isGone: false, error: null };
const opened = (note: number, view: number) => ({ note, view, snapshot: { version: 3, head: "", body: "a" }, state: CLEAN });
const news = (from: number) => ({ from, updates: [] });

let openLiveNote: typeof import("./liveNotesClient").openLiveNote;

beforeEach(async () => {
  calls.length = 0;
  answer = async (command) => (command === "live_note_open" ? opened(7, 1) : undefined);
  vi.resetModules();
  ({ openLiveNote } = await import("./liveNotesClient"));
});

describe("a view of a live note", () => {
  it("is opened once the page can hear of it and has left what it showed before", async () => {
    await openLiveNote(FILE);
    await openLiveNote(FILE);
    expect(calls).toEqual(["listen live-note", "live_notes_begin", "live_note_open", "live_note_open"]);
  });

  it("hears what was told before its number was known, and before it listened", async () => {
    let finish = (_: unknown) => {};
    answer = async (command) => (command === "live_note_open" ? new Promise((resolve) => (finish = resolve)) : undefined);
    const opening = openLiveNote(FILE);
    await vi.waitFor(() => expect(calls).toContain("live_note_open"));
    tell({ note: 7, kind: "edited", news: news(3) });
    tell({ note: 8, kind: "edited", news: news(90) });
    finish(opened(7, 1));
    const note = await opening;
    tell({ note: 7, kind: "edited", news: news(4) });
    const heard: number[] = [];
    note.listen(({ from }) => heard.push(from), () => {});
    tell({ note: 7, kind: "edited", news: news(5) });
    expect(heard).toEqual([3, 4, 5]);
  });

  it("shares a note with another view in the window, and leaves alone", async () => {
    const [a, b] = [await openLiveNote(FILE), await openLiveNote(FILE)];
    const heard: string[] = [];
    a.listen(() => heard.push("a"), (state) => heard.push(`a ${state.isUnsaved}`));
    b.listen(() => heard.push("b"), () => {});
    tell({ note: 7, kind: "edited", news: news(3) });
    await b.close();
    tell({ note: 7, kind: "state", state: { ...CLEAN, isUnsaved: true } });
    expect(heard).toEqual(["a", "b", "a true"]);
  });

  it("can be opened after the first try to begin failed", async () => {
    answer = async () => Promise.reject(new Error("not yet"));
    await expect(openLiveNote(FILE)).rejects.toThrow("not yet");
    answer = async (command) => (command === "live_note_open" ? opened(7, 1) : undefined);
    await expect(openLiveNote(FILE)).resolves.toMatchObject({ view: 1 });
  });
});
