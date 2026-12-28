// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

import { FileNotFoundError, FileNotUtf8Error, FileTooLargeError } from "../../lib/workspace/fileErrors";

const ipc = vi.hoisted(() => ({
  readFile: vi.fn(),
  externalReadFile: vi.fn(),
}));
vi.mock("../../lib/ipc/filesClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/filesClient")>();
  return { ...original, readFile: ipc.readFile };
});
vi.mock("../../lib/ipc/externalFilesClient", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../lib/ipc/externalFilesClient")>();
  return { ...original, externalReadFile: ipc.externalReadFile };
});

const toast = vi.hoisted(() => ({ showErrorToast: vi.fn() }));
vi.mock("../../features/toast/toastStore", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../features/toast/toastStore")>();
  return { ...original, showErrorToast: toast.showErrorToast };
});

const persistence = vi.hoisted(() => ({ persistTabs: vi.fn() }));
vi.mock("./persistence", async (importOriginal) => {
  const original = await importOriginal<typeof import("./persistence")>();
  return { ...original, persistTabs: persistence.persistTabs };
});

const { loadBufferIfMissing } = await import("./bufferLoader");

const LOOSE = "/Users/me/Downloads/gone.md";

function store(over: Record<string, unknown>) {
  let state = {
    largeFiles: {} as Record<string, number>,
    notUtf8Files: {} as Record<string, number>,
    focusedArea: "loose",
    workspaces: [
      {
        id: "loose",
        kind: "loose",
        scanState: "ready",
        files: [{ relativePath: LOOSE }],
        openFilePaths: [LOOSE],
        activeFilePath: LOOSE,
        fileContents: {},
        ...over,
      },
    ],
  };
  const get = () => state as never;
  const set = (patch: unknown) => {
    const next = typeof patch === "function" ? (patch as (s: unknown) => object)(state) : patch;
    state = { ...state, ...(next as object) } as typeof state;
  };
  return { get, set: set as never, workspace: () => state.workspaces[0], largeFiles: () => state.largeFiles, notUtf8Files: () => state.notUtf8Files };
}

beforeEach(() => {
  ipc.readFile.mockReset();
  ipc.externalReadFile.mockReset();
  toast.showErrorToast.mockClear();
  persistence.persistTabs.mockClear();
});

describe("a tab whose file cannot be read", () => {
  it("closes, and says so, when the file is gone but still listed", async () => {
    // The loose list is the registry of files the user opened, which outlives
    // the file: without this the tab sits on "Still opening…" for good.
    ipc.externalReadFile.mockRejectedValue(new FileNotFoundError("No such file or directory"));
    const { get, set, workspace } = store({});

    await loadBufferIfMissing(set, get, "loose", LOOSE);

    expect(workspace().openFilePaths).toEqual([]);
    expect(toast.showErrorToast).toHaveBeenCalledWith(expect.stringContaining(LOOSE));
  });

  it("closes quietly when the list has already dropped the file", async () => {
    // The tree no longer offers it, so the tab going is the expected end of it.
    ipc.readFile.mockRejectedValue(new Error("read hiccup"));
    const { get, set, workspace } = store({ id: "ws", kind: "directory", files: [] });

    await loadBufferIfMissing(set, get, "ws", LOOSE);

    expect(workspace().openFilePaths).toEqual([]);
    expect(toast.showErrorToast).not.toHaveBeenCalled();
  });

  it("keeps the tab when the read merely failed and the file is still listed", async () => {
    // A permissions blip or an evicted iCloud copy is not a missing file:
    // closing the tab would throw away what the user was reading.
    ipc.readFile.mockRejectedValue(new Error("Operation not permitted"));
    const { get, set, workspace } = store({ id: "ws", kind: "directory" });

    await loadBufferIfMissing(set, get, "ws", LOOSE);

    expect(workspace().openFilePaths).toEqual([LOOSE]);
    expect(toast.showErrorToast).toHaveBeenCalledWith("Operation not permitted");
  });
});

describe("a file too large to read whole", () => {
  const LARGE = { id: "ws", kind: "directory", files: [{ relativePath: "big.md" }], openFilePaths: ["big.md"], activeFilePath: "big.md" };

  it("keeps its tab, gets no buffer, and is marked with its size", async () => {
    // The screen that shows it a window at a time is chosen by this mark.
    ipc.readFile.mockRejectedValue(new FileTooLargeError(6_000_000));
    const { get, set, workspace, largeFiles } = store(LARGE);
    await loadBufferIfMissing(set, get, "ws", "big.md");
    expect(workspace().openFilePaths).toEqual(["big.md"]);
    expect(workspace().fileContents).toEqual({});
    expect(largeFiles()).toEqual({ "ws\nbig.md": 6_000_000 });
    expect(toast.showErrorToast).not.toHaveBeenCalled();
  });

  it("is not read again once it is known to be large", async () => {
    ipc.readFile.mockRejectedValue(new FileTooLargeError(6_000_000));
    const { get, set } = store(LARGE);
    await loadBufferIfMissing(set, get, "ws", "big.md");
    await loadBufferIfMissing(set, get, "ws", "big.md");
    expect(ipc.readFile).toHaveBeenCalledTimes(1);
  });
});

describe("a file that is not UTF-8 text", () => {
  const OTHER = { id: "ws", kind: "directory", files: [{ relativePath: "old.md" }], openFilePaths: ["old.md"], activeFilePath: "old.md" };

  it("keeps its tab, gets no buffer to edit, and is marked", async () => {
    ipc.readFile.mockRejectedValue(new FileNotUtf8Error());
    const { get, set, workspace, notUtf8Files } = store(OTHER);
    await loadBufferIfMissing(set, get, "ws", "old.md");
    expect(workspace().openFilePaths).toEqual(["old.md"]);
    expect(workspace().fileContents).toEqual({});
    expect(notUtf8Files()).toEqual({ "ws\nold.md": 1 });
    await loadBufferIfMissing(set, get, "ws", "old.md");
    expect(notUtf8Files()).toEqual({ "ws\nold.md": 2 });
    expect(toast.showErrorToast).not.toHaveBeenCalled();
  });

  it("opens once it has been saved as UTF-8", async () => {
    ipc.readFile.mockRejectedValueOnce(new FileNotUtf8Error());
    const { get, set, workspace, notUtf8Files } = store(OTHER);
    await loadBufferIfMissing(set, get, "ws", "old.md");
    ipc.readFile.mockResolvedValueOnce({ content: "caf\u00e9", lastModifiedMs: 2 });
    await loadBufferIfMissing(set, get, "ws", "old.md");
    expect(Object.keys(workspace().fileContents)).toEqual(["old.md"]);
    expect(notUtf8Files()).toEqual({});
  });
});
