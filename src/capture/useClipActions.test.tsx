// @vitest-environment jsdom
import { renderHook } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import type { ClipboardSummary } from "./captureApi";
import { fakeCaptureApi } from "./testing/fakeCaptureApi";
import { useClipActions } from "./useClipActions";

const entry = (id: string, copiedAt: number) =>
  ({ id, kind: "text", preview: id, characters: 1, rich: false, sourceName: null, copiedAt, pinned: false }) as ClipboardSummary;

function setup(items: ClipboardSummary[]) {
  const { api } = fakeCaptureApi();
  const close = vi.fn(async () => {});
  const input = (list: ClipboardSummary[]) => ({
    api, items: list, activeNote: null, createNote: vi.fn(), close, show: vi.fn(), inEditor: vi.fn(), editorOf: vi.fn(() => null),
  });
  return { api, close, input, items };
}

describe("useClipActions", () => {
  it("stays one object while the list of clips changes, so rows holding it are not drawn again", () => {
    const { input, items } = setup([entry("a", 1)]);
    const hook = renderHook((list: ClipboardSummary[]) => useClipActions(input(list)), { initialProps: items });
    const first = hook.result.current;
    hook.rerender([entry("n", 2), ...items]);
    expect(hook.result.current).toBe(first);
  });

  it("uses the clips as they are now, oldest copy first, then closes", async () => {
    const { api, close, input, items } = setup([entry("a", 1)]);
    const hook = renderHook((list: ClipboardSummary[]) => useClipActions(input(list)), { initialProps: items });
    hook.rerender([entry("n", 2), ...items]);
    hook.result.current.use(["n", "a"]);
    await vi.waitFor(() => expect(close).toHaveBeenCalled());
    expect(api.clipboard.copy).toHaveBeenCalledWith(["a", "n"]);
  });
});
