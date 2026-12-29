import { useEffect } from "react";
import { subscribeToWorkspaceFs } from "../lib/ipc/fileWatcherClient";
import { listenHere } from "../lib/ipc/windowsClient";
import { isTauriRuntime } from "../lib/runtime/desktopRuntime";
import { AppShell } from "./AppShell";
import { lookAtNoteFiles } from "../lib/ipc/liveNotesClient";
import { useWorkspaceStore } from "./workspaceStore";
import { useUiStore } from "./store/uiStore";
import { openPathFromOs, useExternalFileOpen } from "../features/workspace/useExternalFileOpen";
import { useServiceNewNote } from "../features/workspace/useServiceNewNote";
import { useShareInbox } from "../features/workspace/useShareInbox";
import { useNewItemActions } from "../features/workspace/useNewItemActions";
import { leaveChatNotShown } from "./store/conversationsHelpers";
import { useSaveOnExit } from "./useSaveOnExit";
import { useSharedPrefs } from "./useSharedPrefs";
import { useWindowNews } from "./useWindowNews";
import { MARKDOWN_EXTENSIONS, PLAIN_TEXT_EXTENSIONS } from "../lib/documents/documentKind";

/**
 * The main app screen (mounted by AppRouter once boot + onboarding are done).
 * Owns the workspace-level effects (file scan, fs-watch, ⌘S, unsaved-warning)
 * and renders the shell immediately. Subscribes to only `activeWorkspaceId`
 * (changes on workspace switch, never on a keystroke), so document churn lives
 * entirely in the leaf regions under AppShell, not here.
 */
export function MainApp() {
  const activeWorkspaceId = useWorkspaceStore((state) => state.activeWorkspaceId);
  const handleFsEvent = useWorkspaceStore((state) => state.handleFsEvent);
  const loadActiveWorkspaceFiles = useWorkspaceStore((state) => state.loadActiveWorkspaceFiles);
  const refreshWorkspaceTree = useWorkspaceStore((state) => state.refreshWorkspaceTree);
  const saveActiveFile = useWorkspaceStore((state) => state.saveActiveFile);
  const hasFolder = activeWorkspaceId !== null;
  const openSearch = useUiStore((state) => state.openSearch);

  useSaveOnExit();
  useWindowNews();
  useSharedPrefs();
  useNewItemMenu(hasFolder);
  // OS-opened files (Finder Open-With). Mounted HERE — after boot hydration —
  // so the cold-start drain routes against the real workspace list; earlier
  // arrivals stay buffered on the Rust side until this mounts.
  useExternalFileOpen();
  useServiceNewNote(hasFolder);
  useShareInbox();

  // Native menu routing: View → Focus Mode (⌘⇧D), Compose → Settings… (⌘,),
  // and File → Open File… (⌘O, a picker routed exactly like a Finder open —
  // in-workspace files select in place, anything else joins External files).
  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }
    const unlistens = [
      listenHere("menu://focus-mode", () => {
        useUiStore.getState().toggleFocusMode();
      }),
      listenHere("menu://settings", () => {
        useUiStore.getState().openSettings();
      }),
      listenHere("menu://open-file", () => {
        void (async () => {
          const { open } = await import("@tauri-apps/plugin-dialog");
          const picked = await open({
            multiple: true,
            filters: [
              {
                name: "Markdown and text",
                extensions: [...MARKDOWN_EXTENSIONS, ...PLAIN_TEXT_EXTENSIONS],
              },
            ],
          });
          const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
          for (const path of paths) {
            await openPathFromOs(path);
          }
        })();
      }),
    ];
    return () => {
      for (const unlisten of unlistens) {
        void unlisten.then((off) => off());
      }
    };
  }, []);

  useEffect(() => {
    if (!activeWorkspaceId) {
      return;
    }
    void loadActiveWorkspaceFiles();
    return () => leaveChatNotShown(useWorkspaceStore.getState, activeWorkspaceId);
  }, [activeWorkspaceId, loadActiveWorkspaceFiles]);

  useEffect(() => {
    if (!activeWorkspaceId) {
      return;
    }
    let cancelled = false;
    let unsubscribe: (() => void) | null = null;

    subscribeToWorkspaceFs(activeWorkspaceId, (event) => {
      void handleFsEvent(activeWorkspaceId, event);
    })
      .then((unlisten) => {
        if (cancelled) {
          unlisten();
        } else {
          unsubscribe = unlisten;
        }
      })
      .catch(() => {
        // ignore — fs events are best-effort
      });

    return () => {
      cancelled = true;
      if (unsubscribe) {
        unsubscribe();
      }
    };
  }, [activeWorkspaceId, handleFsEvent]);

  // Compensating refresh on window focus (VS Code does the same): whatever a
  // watcher gap missed while the app was in the background gets reconciled the
  // moment the user comes back. Storm-guarded + min-interval in the store, so
  // cmd-tabbing around doesn't re-walk the vault.
  useEffect(() => {
    if (!activeWorkspaceId) {
      return;
    }
    function onFocus() {
      void refreshWorkspaceTree(activeWorkspaceId ?? undefined);
      // A file outside every workspace may have had its watch miss something too.
      void lookAtNoteFiles().catch(() => undefined);
    }
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [activeWorkspaceId, refreshWorkspaceTree]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      const mod = event.metaKey || event.ctrlKey;
      if (mod && !event.shiftKey && !event.altKey && event.key === "s") {
        event.preventDefault();
        void saveActiveFile();
        return;
      }
      // ⌘⇧F (Ctrl+Shift+F) opens workspace file search — ⌘S is save, ⌘P is print.
      if (mod && event.shiftKey && !event.altKey && event.key.toLowerCase() === "f") {
        event.preventDefault();
        if (hasFolder) openSearch();
        return;
      }
      // ⌘⇧D toggles focus mode. In the packaged app the native View
      // menu's accelerator normally consumes this first; this handler is the
      // browser-preview path and the fallback.
      if (mod && event.shiftKey && !event.altKey && event.key.toLowerCase() === "d") {
        event.preventDefault();
        useUiStore.getState().toggleFocusMode();
        return;
      }
      // Esc leaves focus mode — only when nothing else consumed it (editor
      // bubbles, menus, and dialogs all preventDefault their Esc).
      if (
        event.key === "Escape" &&
        !event.defaultPrevented &&
        useUiStore.getState().focusMode
      ) {
        useUiStore.getState().toggleFocusMode();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [hasFolder, saveActiveFile, openSearch]);

  // Render the shell immediately — the active workspace's file scan runs in the
  // background (loadActiveWorkspaceFiles above) and streams into the file tree,
  // which shows its own loading state. Gating the whole app on the scan made a
  // large iCloud vault wait seconds at launch (and stick if the scan stalled).
  return <AppShell />;
}

/**
 * File → New Note (⌘N) and New Folder (⌘⇧N).
 *
 * Both need a folder to create into, so neither is heard before there is one. The sidebar's "+ New" menu has
 * advertised these two shortcuts since it was built with nothing bound to them.
 */
function useNewItemMenu(hasFolder: boolean): void {
  const { newNote, newFolder } = useNewItemActions();

  useEffect(() => {
    if (!isTauriRuntime() || !hasFolder) {
      return;
    }
    const unlistens = [
      listenHere("menu://new-note", () => newNote()),
      listenHere("menu://new-folder", () => newFolder()),
    ];
    return () => {
      void Promise.all(unlistens).then((fns) => {
        for (const off of fns) {
          off();
        }
      });
    };
  }, [hasFolder, newNote, newFolder]);
}
