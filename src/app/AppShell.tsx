import { type CSSProperties } from "react";
import { EditorRegion } from "../features/editor/EditorRegion";
import { PerfProfiler } from "../lib/perf/PerfProfiler";
import { WorkspaceSidebar } from "../features/workspace/WorkspaceSidebar";
import { ChooseFolder } from "../features/workspace/ChooseFolder";
import { NoWorkspaceWelcome } from "../features/workspace/NoWorkspaceWelcome";
import { WorkspaceSearchPopover } from "../features/workspace/WorkspaceSearchPopover";
import { SettingsDialog } from "../features/settings/SettingsDialog";
import { ChatRegion } from "../features/chat/ChatRegion";
import { useWorkspaceStore } from "./workspaceStore";
import { shellView } from "./shellView";
import { useUiStore } from "./store/uiStore";

/**
 * The layout shell for the editor / chat / sidebar — the "main app" chrome.
 * Deliberately subscribes to only **narrow** state: the pane-visibility UI
 * flags and which view to show. Both are primitives, so the
 * shell re-renders on pane toggles / workspace switches — never on a keystroke.
 * The document-heavy regions (EditorRegion, ChatRegion, WorkspaceSidebar) each
 * self-subscribe, so content churn stays contained to the editor region.
 */
export function AppShell() {
  // A primitive, so an edit, which changes a workspace object, does not render
  // the shell again.
  const view = useWorkspaceStore(shellView);
  const editorOpen = useUiStore((state) => state.editorOpen);
  const chatOpen = useUiStore((state) => state.chatOpen);
  const sidebarCollapsed = useUiStore((state) => state.sidebarCollapsed);
  // Focus mode is a LAYOUT OVERRIDE: the pane flags above stay
  // untouched while it's on, so leaving focus restores the exact previous
  // layout — including across restarts (the flag persists, the panes don't
  // need to).
  const focusMode = useUiStore((state) => state.focusMode);
  // Committed pane widths. Live dragging writes the CSS var on the
  // element directly; these only change on release, so the shell re-renders
  // once per drag, not per pixel.
  const sidebarWidthPx = useUiStore((state) => state.sidebarWidthPx);
  const chatWidthPx = useUiStore((state) => state.chatWidthPx);
  const settingsOpen = useUiStore((state) => state.settingsOpen);
  const closeSettings = useUiStore((state) => state.closeSettings);

  return (
    <>
      <div className="app-shell">
        {/* The global Carbon Header is gone in this redesign: app-name ownership
          * moves to the macOS menu bar, the workspace switcher + New + Settings
          * live in the sidebar, and the chat-toggle lives in the editor toolbar.
          * `titleBarStyle: Overlay` overlays the traffic lights onto the sidebar
          * titlebar row, so there's nothing left for a top header to host. */}
        {view === "welcome" ? <NoWorkspaceWelcome /> : null}
        {view === "chooseFolder" ? <ChooseFolder /> : null}
        {view === "panes" ? (
          <div
            className={
              focusMode
                ? "workspace workspace--focus"
                : [
                    "workspace",
                    editorOpen ? "workspace--editor-open" : "",
                    chatOpen ? "workspace--chat-open" : "",
                    sidebarCollapsed ? "workspace--sidebar-collapsed" : "",
                  ]
                    .filter(Boolean)
                    .join(" ")
            }
            style={
              {
                ...(sidebarWidthPx ? { "--sidebar-w": `${sidebarWidthPx}px` } : {}),
                ...(chatWidthPx ? { "--chat-w": `${chatWidthPx}px` } : {}),
              } as CSSProperties
            }
          >
            {focusMode ? null : (
              <PerfProfiler id="sidebar">
                <WorkspaceSidebar />
              </PerfProfiler>
            )}
            {editorOpen || focusMode ? (
              <PerfProfiler id="editor">
                <EditorRegion />
              </PerfProfiler>
            ) : null}
            {chatOpen && !focusMode ? (
              <PerfProfiler id="chat">
                <ChatRegion />
              </PerfProfiler>
            ) : null}
          </div>
        ) : null}
      </div>
      <WorkspaceSearchPopover />
      {settingsOpen ? <SettingsDialog onClose={() => closeSettings()} /> : null}
    </>
  );
}
