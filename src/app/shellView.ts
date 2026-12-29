import type { WorkspaceState } from "./store/types";

export type ShellView = "panes" | "chooseFolder" | "welcome";

/** What the window shows. A file from outside every folder needs the editor
 *  even in a window that has no folder. */
export function shellView({
  activeWorkspaceId,
  focusedArea,
  workspaces,
}: Pick<WorkspaceState, "activeWorkspaceId" | "focusedArea" | "workspaces">): ShellView {
  const folders = workspaces.filter((workspace) => workspace.kind === "real");
  if (focusedArea === "loose" || folders.some((folder) => folder.id === activeWorkspaceId)) return "panes";
  return folders.length > 0 ? "chooseFolder" : "welcome";
}
