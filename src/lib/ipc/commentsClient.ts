import { invoke } from "@tauri-apps/api/core";
import { withChanges, type CommentChanges } from "../../app/workspace/commentChanges";
import type { WorkspaceCommentThread } from "../../features/comments/commentModel";
import { isTauriRuntime } from "../runtime/desktopRuntime";

const fallbackCommentsByWorkspace = new Map<string, WorkspaceCommentThread[]>();

export async function loadWorkspaceComments(
  workspaceId: string,
): Promise<WorkspaceCommentThread[]> {
  if (!isTauriRuntime()) {
    return [...(fallbackCommentsByWorkspace.get(workspaceId) ?? [])];
  }
  return invoke<WorkspaceCommentThread[]>("metadata_load_comments", { workspaceId });
}

/** Saves these changes, and leaves the other comments alone. */
export async function changeWorkspaceComments(
  workspaceId: string,
  changes: CommentChanges,
): Promise<void> {
  if (!isTauriRuntime()) {
    fallbackCommentsByWorkspace.set(workspaceId, withChanges(fallbackCommentsByWorkspace.get(workspaceId) ?? [], changes));
    return;
  }
  await invoke<void>("metadata_change_comments", { workspaceId, ...changes });
}

export function _resetFallbackCommentsForTests() {
  fallbackCommentsByWorkspace.clear();
}
