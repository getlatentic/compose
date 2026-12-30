import type { WorkspaceCommentThread } from "../../features/comments/commentModel";
import type { LlmContextSnapshotInput, WorkspaceChatThread, WorkspaceContextItem, WorkspaceFileContextItem } from "./types";

/**
 * What the chat is told about: files and comments added as context.
 */

export function setCurrentTabContext(
  chatThread: WorkspaceChatThread,
  workspaceId: string,
  filePath: string,
): WorkspaceChatThread {
  if (!filePath) {
    return {
      ...chatThread,
      contextItems: [],
    };
  }

  return {
    ...chatThread,
    contextItems: [
      {
        id: createContextId(workspaceId, filePath),
        kind: "file",
        label: filePath,
        path: filePath,
        workspaceId,
      },
    ],
  };
}

function fileContextItem(workspaceId: string, filePath: string): WorkspaceFileContextItem {
  return {
    id: createContextId(workspaceId, filePath),
    kind: "file",
    label: filePath,
    path: filePath,
    workspaceId,
  };
}

/**
 * Add a file as chat context (deduped by id), with an explicit display label —
 * for an attachment whose label isn't its path (e.g. "Pasted text (12 KB)").
 * Re-adding the same path replaces the existing chip so the label stays current.
 */
export function addFileContextItem(
  chatThread: WorkspaceChatThread,
  workspaceId: string,
  filePath: string,
  label: string,
  origin?: "external",
): WorkspaceChatThread {
  const item: WorkspaceFileContextItem = {
    ...fileContextItem(workspaceId, filePath),
    label,
    ...(origin ? { origin } : {}),
  };
  const withoutDup = chatThread.contextItems.filter((existing) => existing.id !== item.id);
  return { ...chatThread, contextItems: [...withoutDup, item] };
}

/** Remove a chat context item by id (a chip's ✕). */
export function removeContextItem(
  chatThread: WorkspaceChatThread,
  id: string,
): WorkspaceChatThread {
  return {
    ...chatThread,
    contextItems: chatThread.contextItems.filter((item) => item.id !== id),
  };
}

function commentContextItem(
  workspaceId: string,
  comment: WorkspaceCommentThread,
): WorkspaceContextItem {
  return {
    anchor: comment.anchor,
    commentBody: comment.body,
    filePath: comment.filePath,
    id: `${workspaceId}:${comment.id}`,
    kind: "comment",
    label: `Comment on ${comment.filePath}`,
    path: comment.filePath,
    range: comment.anchor.range,
    selectedText: comment.anchor.selectedText,
    surroundingContext: `${comment.anchor.prefix}${comment.anchor.selectedText}${comment.anchor.suffix}`,
    workspaceId,
  };
}

/**
 * Attach one or more comments (with their files, deduped) as the chat's
 * context — the basis for "Send N comments to chat". `createPromptWithContext`
 * already renders multiple comment blocks, so N just works downstream.
 */
export function setCommentsChatContext(
  chatThread: WorkspaceChatThread,
  workspaceId: string,
  comments: WorkspaceCommentThread[],
): WorkspaceChatThread {
  const seenFiles = new Set<string>();
  const fileItems: WorkspaceContextItem[] = [];
  const commentItems: WorkspaceContextItem[] = [];
  for (const comment of comments) {
    if (!seenFiles.has(comment.filePath)) {
      seenFiles.add(comment.filePath);
      fileItems.push(fileContextItem(workspaceId, comment.filePath));
    }
    commentItems.push(commentContextItem(workspaceId, comment));
  }
  return { ...chatThread, contextItems: [...fileItems, ...commentItems] };
}

export function setCommentChatContext(
  chatThread: WorkspaceChatThread,
  workspaceId: string,
  comment: WorkspaceCommentThread,
): WorkspaceChatThread {
  return setCommentsChatContext(chatThread, workspaceId, [comment]);
}

export function createLlmContextSnapshots(
  contextItems: WorkspaceContextItem[],
): LlmContextSnapshotInput[] {
  return contextItems.map((item) => {
    if (item.kind === "file") {
      return {
        filePath: item.path,
        kind: "file",
      };
    }

    return {
      anchor: item.anchor,
      filePath: item.filePath,
      kind: "comment",
      selectedTextSnapshot: item.selectedText,
      sourceCommentId: item.id.split(":").slice(1).join(":") || item.id,
      sourceRange: item.range,
      surroundingContextSnapshot: item.surroundingContext,
    };
  });
}

/**
 * The display labels of the files currently attached as context — persisted
 * alongside a conversation so the history list can show its attached-file
 * chips. De-duplicated, file context items only (comment context is anchored
 * to a file already counted). Labels (not paths) since they're user-facing.
 */
export function chatThreadContextFileLabels(thread: WorkspaceChatThread): string[] {
  const labels = thread.contextItems
    .filter((item) => item.kind === "file")
    .map((item) => item.label);
  return Array.from(new Set(labels));
}

export function createContextId(workspaceId: string, filePath: string) {
  return `${workspaceId}:${filePath}`;
}
