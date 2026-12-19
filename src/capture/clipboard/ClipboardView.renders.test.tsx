// @vitest-environment jsdom
//
// A row whose clip did not change must not draw again when the list around it
// does: another clip arrives, the pick moves, a clip is forgotten. `clipText`
// runs once per row draw, so its calls count the draws.
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { CaptureApi, ClipboardSummary } from "../captureApi";
import { fakeCaptureApi } from "../testing/fakeCaptureApi";
import { ClipboardView } from "./ClipboardView";
import { useClipboardHistory } from "./useClipboardHistory";

const draws = vi.hoisted(() => ({ byText: new Map<string, number>() }));
vi.mock("./clipText", async (importOriginal) => {
  const original = await importOriginal<typeof import("./clipText")>();
  return {
    ...original,
    clipText: (item: ClipboardSummary) => {
      draws.byText.set(item.preview, (draws.byText.get(item.preview) ?? 0) + 1);
      return original.clipText(item);
    },
  };
});

const entry = (id: string, copiedAt: number): ClipboardSummary => ({
  id, kind: "text", preview: id, characters: 1, rich: false, sourceName: null, copiedAt, pinned: false,
});

/** A history whose entries keep their own copy times, as real ones do, whatever is added or removed around them. */
function setup() {
  let items = [entry("a", 3000), entry("b", 2000), entry("c", 1000)];
  let changed: () => void = () => undefined;
  const { api } = fakeCaptureApi();
  api.clipboard.history = vi.fn(async () => ({ enabled: true, access: "allowed" as const, items: items.map((item) => ({ ...item })) }));
  api.clipboard.forget = vi.fn(async (id: string) => {
    items = items.filter((item) => item.id !== id);
  });
  api.clipboard.onChanged = vi.fn(async (callback: () => void) => {
    changed = callback;
    return () => undefined;
  });
  return {
    api,
    arrive: (added: ClipboardSummary) => {
      items = [added, ...items];
      changed();
    },
  };
}

const actions = { use: vi.fn(), insert: vi.fn(), newNote: vi.fn() };
const searchRef = { current: null };

function Window({ api }: { api: CaptureApi }) {
  const history = useClipboardHistory(api.clipboard);
  return <ClipboardView api={api} history={history} actions={actions} searchRef={searchRef} />;
}

const drawn = (text: string) => draws.byText.get(text) ?? 0;

describe("the clipboard list", () => {
  beforeEach(() => {
    Element.prototype.scrollIntoView = vi.fn();
    draws.byText.clear();
    // Ages are worked out per minute; hold the minute still.
    vi.spyOn(Date, "now").mockReturnValue(1_700_000_000_000);
  });
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  async function open() {
    const fake = setup();
    render(<Window api={fake.api} />);
    await screen.findByText("c");
    await waitFor(() => expect(screen.getAllByRole("option", { selected: true })).toHaveLength(1));
    draws.byText.clear();
    return fake;
  }

  it("does not draw rows again that a newly copied clip leaves unchanged", async () => {
    const fake = await open();
    act(() => fake.arrive(entry("d", 4000)));
    await screen.findByText("d");
    expect(drawn("b")).toBe(0);
    expect(drawn("c")).toBe(0);
  });

  it("draws only the two rows whose pick changed when another row is picked", async () => {
    await open();
    fireEvent.click(screen.getByText("b"));
    await waitFor(() => expect(screen.getByRole("option", { selected: true }).textContent).toContain("b"));
    expect(drawn("c")).toBe(0);
  });

  it("does not draw the other rows again when a clip is forgotten", async () => {
    const fake = await open();
    fireEvent.click(screen.getByText("b"));
    await waitFor(() => expect(screen.getByRole("option", { selected: true }).textContent).toContain("b"));
    draws.byText.clear();
    fireEvent.click(screen.getAllByRole("button", { name: "Forget" })[2]);
    await waitFor(() => expect(screen.queryByText("c")).toBeNull());
    expect(drawn("a")).toBe(0);
    expect(drawn("b")).toBe(0);
    void fake;
  });
});
