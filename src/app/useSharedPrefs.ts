import { useEffect } from "react";
import { loadUiPrefs, UI_PREFS_KEY } from "../lib/prefs/uiPrefs";
import { HARNESS_PREFS_KEY, loadHarnessPrefs } from "./store/harnessConfig";
import { useHarnessStore } from "./store/harnessStore";
import { useUiStore } from "./store/uiStore";

/** Takes in the preferences another window saved. The browser tells every
 *  window but the one that saved them. */
export function useSharedPrefs(): void {
  useEffect(function followOtherWindows() {
    window.addEventListener("storage", takeIn);
    return () => window.removeEventListener("storage", takeIn);
  }, []);
}

function takeIn({ key }: StorageEvent): void {
  if (key === UI_PREFS_KEY) takeInUiPrefs();
  if (key === HARNESS_PREFS_KEY) takeInHarnessPrefs();
}

function takeInUiPrefs(): void {
  // How a window is laid out is its own.
  const { focusMode: _, formatBarCollapsed: __, sidebarWidthPx: ___, chatWidthPx: ____, ...shared } = loadUiPrefs();
  useUiStore.setState(shared);
}

function takeInHarnessPrefs(): void {
  const prefs = loadHarnessPrefs();
  const isSameAgent = prefs.selectedHarnessId === useHarnessStore.getState().selectedHarnessId;
  // What is known of the agent's readiness is about the one before.
  useHarnessStore.setState(isSameAgent ? prefs : { ...prefs, selectedHarnessReadiness: null });
}
