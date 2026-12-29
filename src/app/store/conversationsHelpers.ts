import { loadActiveConversation, type ConversationSummary } from "../../lib/ipc/conversationsClient";
import { hydrateChatThread } from "../workspace/chatPersistence";
import { resetChatThread } from "../workspace/chatRun";
import type { WorkspaceChatThread } from "../workspace/types";
import { updateWorkspace } from "./internals";
import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";

/**
 * Grace window for the soft-delete undo affordance. The conversation leaves
 * the list immediately, but the persisted delete only commits after this
 * delay — so an Undo within the window cancels the IPC entirely and the row
 * is restored with no server round-trip.
 */
export const CONVERSATION_DELETE_GRACE_MS = 6000;

/** Pending soft-deletes keyed by `${workspaceId}:${conversationId}`, so Undo
 * can cancel the timer before it fires. Module-level: timers outlive any one
 * render and there is exactly one store. */
export const conversationDeleteTimers = new Map<string, ReturnType<typeof setTimeout>>();

/** Replace one workspace's conversation list via a transform. */
export function patchConversationList(
  conversations: Record<string, ConversationSummary[]>,
  workspaceId: string,
  transform: (list: ConversationSummary[]) => ConversationSummary[],
): Record<string, ConversationSummary[]> {
  return { ...conversations, [workspaceId]: transform(conversations[workspaceId] ?? []) };
}

/** Whether a reply is under way. Its run is bound to the live thread. */
export function isChatRunning(thread: WorkspaceChatThread): boolean {
  return Boolean(thread.activeRunId) || thread.runState === "starting" || thread.runState === "streaming";
}

/** Whether the thread is a new chat nothing was said in. */
export function isChatEmpty(thread: WorkspaceChatThread | undefined): boolean {
  return !thread || (!thread.conversationId && thread.messages.length === 0 && !isChatRunning(thread));
}

/**
 * The open conversation left the list (archived or deleted): open the one used
 * last that no other window has, or a fresh empty chat when there is none.
 */
export async function openNextConversationOrReset(
  get: WorkspaceStoreGet,
  set: WorkspaceStoreSet,
  workspaceId: string,
  leftId: string,
): Promise<void> {
  const threadNow = () => get().workspaces.find((item) => item.id === workspaceId)?.chatThread;
  const isStillThere = () => {
    const thread = threadNow();
    return thread?.conversationId === leftId && !isChatRunning(thread);
  };
  if (!isStillThere()) return;
  const next = await loadActiveConversation(workspaceId, leftId).catch(() => null);
  if (!isStillThere()) return;
  set((state) => ({
    workspaces: updateWorkspace(state.workspaces, workspaceId, (item) => ({
      ...item,
      chatThread: next
        ? hydrateChatThread(item.chatThread, next)
        : { ...resetChatThread(item.chatThread), conversationId: null },
    })),
  }));
}
