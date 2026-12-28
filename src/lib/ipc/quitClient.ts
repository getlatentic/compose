import { isTauriRuntime } from "../runtime/desktopRuntime";

/** Matches `SAVE_BEFORE_QUIT` in `src-tauri/src/quit.rs`. */
const SAVE_BEFORE_QUIT = "save-before-quit";

/**
 * Has quitting wait for `save`. ⌘Q, the Dock's Quit and shutting the Mac down
 * end the app without closing its windows, so the app asks for this instead.
 * It quits even when `save` fails: a person is never kept from quitting.
 */
export async function saveBeforeQuit(save: () => Promise<unknown>): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  const [{ invoke }, { getCurrentWindow }] = await Promise.all([
    import("@tauri-apps/api/core"),
    import("@tauri-apps/api/window"),
  ]);
  const unlisten = await getCurrentWindow().listen(SAVE_BEFORE_QUIT, async () => {
    try {
      await save();
    } finally {
      await invoke("quit_saved");
    }
  });
  await invoke("quit_waits_for_window");
  return unlisten;
}
