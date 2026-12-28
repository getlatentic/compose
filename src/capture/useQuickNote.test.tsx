// @vitest-environment jsdom
import { act, renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { fakeCaptureApi } from "./testing/fakeCaptureApi";
import { useQuickNote } from "./useQuickNote";

describe("the quick note", () => {
  it("keeps what was typed a moment ago when the app quits with it open", async () => {
    const fake = fakeCaptureApi();
    const { result } = renderHook(() => useQuickNote(fake.api));
    await waitFor(() => expect(result.current.notes.loaded).toBe(true));
    const { id } = result.current.notes.active!;

    act(() => result.current.notes.edit(id, "Half a thought"));
    expect(fake.notes.get(id)).toBeUndefined();
    await act(() => fake.quit());
    expect(fake.notes.get(id)?.body).toBe("Half a thought");
  });
});
