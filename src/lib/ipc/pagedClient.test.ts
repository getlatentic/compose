import { beforeEach, describe, expect, it, vi } from "vitest";

import { openPagedFile } from "./pagedClient";

const BIG = { kind: "external", path: "/Big.md" } as const;

let hear: (id: number) => void = () => {};
let onInvoke: (command: string) => void = () => {};

vi.mock("../runtime/desktopRuntime", () => ({ isTauriRuntime: () => true }));
vi.mock("./windowsClient", () => ({
  listenHere: async (_event: string, handle: (id: number) => void) => {
    hear = handle;
    return () => {};
  },
}));
vi.mock("./filesClient", () => ({
  invokeFile: async (command: string) => {
    onInvoke(command);
    return { id: 7, size: 10, version: 2, isSaved: true };
  },
}));

beforeEach(() => {
  onInvoke = () => {};
});

describe("a large file another window changes", () => {
  it("is known to have changed while it was still opening", async () => {
    const changed = vi.fn();
    onInvoke = () => hear(7);
    await openPagedFile(BIG, changed);
    expect(changed).toHaveBeenCalledOnce();
  });

  it("is not confused with another file", async () => {
    const changed = vi.fn();
    onInvoke = () => hear(8);
    await openPagedFile(BIG, changed);
    hear(8);
    expect(changed).not.toHaveBeenCalled();
    hear(7);
    expect(changed).toHaveBeenCalledOnce();
  });
});
