// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it } from "vitest";
import { UI_PREFS_KEY } from "../lib/prefs/uiPrefs";
import { HARNESS_PREFS_KEY } from "./store/harnessConfig";
import { useHarnessStore } from "./store/harnessStore";
import { useUiStore } from "./store/uiStore";
import { useSharedPrefs } from "./useSharedPrefs";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

function Window() {
  useSharedPrefs();
  return null;
}

let root: Root;

beforeEach(() => {
  root = createRoot(document.createElement("div"));
  act(() => root.render(<Window />));
});

afterEach(() => {
  act(() => root.unmount());
  localStorage.clear();
});

/** What another window saved, as this one hears of it. */
function savedElsewhere(key: string, prefs: object) {
  localStorage.setItem(key, JSON.stringify(prefs));
  window.dispatchEvent(new StorageEvent("storage", { key }));
}

it("takes in the theme another window chose and keeps its own layout", () => {
  useUiStore.setState({ focusMode: true, sidebarWidthPx: 300, theme: "light" });
  savedElsewhere(UI_PREFS_KEY, { theme: "dark", focusMode: false, sidebarWidthPx: 200 });
  expect(useUiStore.getState()).toMatchObject({ theme: "dark", focusMode: true, sidebarWidthPx: 300 });
});

it("does not undo that choice when it saves one of its own", () => {
  savedElsewhere(UI_PREFS_KEY, { theme: "dark" });
  useUiStore.getState().setSoundOnComplete(false);
  expect(JSON.parse(localStorage.getItem(UI_PREFS_KEY) ?? "{}")).toMatchObject({ theme: "dark", soundOnComplete: false });
});

it("takes in the agent another window chose, with its readiness still to be asked", () => {
  useHarnessStore.setState({ selectedHarnessId: "claude", selectedHarnessReadiness: { ready: true } as never });
  savedElsewhere(HARNESS_PREFS_KEY, { selectedHarnessId: "codex" });
  expect(useHarnessStore.getState()).toMatchObject({ selectedHarnessId: "codex", selectedHarnessReadiness: null });
});
