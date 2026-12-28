import { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { saveBeforeQuit } from "../lib/ipc/quitClient";
import { isTauriRuntime } from "../lib/runtime/desktopRuntime";
import { within } from "../lib/within";
import { saveEverything } from "./saveEverything";
import { useWorkspaceStore } from "./workspaceStore";

/** As long as quitting waits, in `quit.rs`. */
const LONGEST_SAVE_MS = 5000;

/**
 * Persist every dirty buffer, and every large file on screen, before the app
 * closes.
 *
 * On desktop there are two ways out, and each waits for the save: closing the
 * window, which asks it first, and quitting, which does not and so is told to
 * wait. Both write all unsaved edits (active and background tabs), even
 * keystrokes still inside the 500ms editor debounce. A save that fails, or
 * never ends, still lets the window close so the user is never trapped. The browser preview can't await an async save during `unload`, so it
 * falls back to the native unsaved-changes warning.
 */
export function useSaveOnExit() {
  useEffect(() => {
    if (isTauriRuntime()) {
      let unlisten: (() => void) | undefined;
      let closing = false;
      const win = getCurrentWindow();
      void win
        .onCloseRequested(async (event) => {
          event.preventDefault();
          if (closing) {
            return;
          }
          closing = true;
          try {
            await within(LONGEST_SAVE_MS, saveEverything());
          } finally {
            try {
              // Requires `core:window:allow-destroy` in the capability — without
              // it this rejects and the red button silently does nothing.
              await win.destroy();
            } catch {
              // Destroy failed (e.g. a missing permission): re-arm so the next
              // close click retries the whole path instead of stranding the
              // window behind the spent guard.
              closing = false;
            }
          }
        })
        .then((fn) => {
          unlisten = fn;
        })
        .catch(() => {});
      let stopSavingBeforeQuit: (() => void) | undefined;
      void saveBeforeQuit(saveEverything)
        .then((stop) => {
          stopSavingBeforeQuit = stop;
        })
        .catch(() => {});
      return () => {
        unlisten?.();
        stopSavingBeforeQuit?.();
      };
    }

    function onBeforeUnload(event: BeforeUnloadEvent) {
      const hasDirty = useWorkspaceStore
        .getState()
        .workspaces.some((workspace) =>
          Object.values(workspace.fileContents).some((buffer) => buffer.dirty),
        );
      if (hasDirty) {
        event.preventDefault();
        event.returnValue = "";
      }
    }
    window.addEventListener("beforeunload", onBeforeUnload);
    return () => window.removeEventListener("beforeunload", onBeforeUnload);
  }, []);
}
