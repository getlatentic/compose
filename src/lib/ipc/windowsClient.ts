import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { isTauriRuntime } from "../runtime/desktopRuntime";

/**
 * The main windows. Each has a page, and so a store, of its own: what one
 * changes that another may show, the app tells the others.
 */

/** What another window did. Mirrors `News` in `src-tauri/src/main_windows.rs`. */
export type WindowNews =
  | { kind: "folders" }
  | { kind: "outsideFiles" }
  | { kind: "comments"; workspaceId: string }
  | { kind: "conversations"; workspaceId: string }
  /** A file or folder, by its absolute path, is about to move. `moved` follows. */
  | { kind: "moving"; from: string; to: string }
  | { kind: "moved"; from: string; to: string; isDone: boolean }
  | { kind: "showConversation"; workspaceId: string; conversationId: string };

const WINDOW_NEWS_EVENT = "window-news";

/** Label of the window every launch opens first. */
const FIRST_WINDOW = "main";

/** Hears an event sent to this window. `listen` of `@tauri-apps/api/event`
 *  would hear those sent to the other windows too. */
export async function listenHere<T>(event: string, hear: (payload: T) => void): Promise<() => void> {
  return getCurrentWebviewWindow().listen<T>(event, ({ payload }) => hear(payload));
}

export async function subscribeToWindowNews(hear: (news: WindowNews) => void): Promise<() => void> {
  return isTauriRuntime() ? listenHere(WINDOW_NEWS_EVENT, hear) : () => {};
}

/** Opens the folder in a window of its own. */
export async function openInNewWindow(workspaceId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("window_open", { workspaceId });
}

/** The ids of the folders the other windows show. */
export async function foldersElsewhere(): Promise<string[]> {
  return isTauriRuntime() ? invoke<string[]>("window_folders_elsewhere") : [];
}

export function isFirstWindow(): boolean {
  return !isTauriRuntime() || getCurrentWebviewWindow().label === FIRST_WINDOW;
}
