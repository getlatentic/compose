import type { ConversationSummary } from "../../lib/ipc/conversationsClient";

/**
 * Pure presentation helpers for the conversation history surfaces — relative
 * time and the date sections of the Chat tab's list.
 */

export type ConversationDateGroup = "Today" | "Yesterday" | "Last 7 days" | "Older";

const DAY_MS = 86_400_000;
const GROUP_ORDER: ConversationDateGroup[] = ["Today", "Yesterday", "Last 7 days", "Older"];

/** Local-time start-of-day for a timestamp. */
function startOfDay(ms: number): number {
  const date = new Date(ms);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

/** Which date section a conversation's last activity falls into. */
export function conversationDateGroup(updatedAt: number, now: number): ConversationDateGroup {
  const today = startOfDay(now);
  const day = startOfDay(updatedAt);
  if (day >= today) {
    return "Today";
  }
  if (day >= today - DAY_MS) {
    return "Yesterday";
  }
  if (day > today - 7 * DAY_MS) {
    return "Last 7 days";
  }
  return "Older";
}

/** A compact "x ago" label, falling back to a short date past a few weeks. */
export function relativeTime(ms: number, now: number): string {
  const diff = Math.max(0, now - ms);
  if (diff < 60_000) {
    return "just now";
  }
  const minutes = Math.floor(diff / 60_000);
  if (minutes < 60) {
    return `${minutes}m ago`;
  }
  const hours = Math.floor(diff / 3_600_000);
  if (hours < 24) {
    return `${hours}h ago`;
  }
  const days = Math.floor(diff / DAY_MS);
  if (days < 7) {
    return `${days}d ago`;
  }
  const weeks = Math.floor(days / 7);
  if (weeks < 5) {
    return `${weeks}w ago`;
  }
  return new Date(ms).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

/** A conversation as the list shows it. */
export interface ListedChat {
  readonly conversation: ConversationSummary;
  readonly workspaceId: string;
  /** The folder it is kept in, named only where the window shows several. */
  readonly folderName?: string;
}

/** A folder of the window, whose conversations the list holds. */
export interface ChatFolder {
  readonly id: string;
  readonly name: string;
}

export interface ChatList {
  readonly sections: readonly { group: ConversationDateGroup; chats: ListedChat[] }[];
  readonly archived: readonly ListedChat[];
}

/**
 * The conversations of every folder in one list, newest first, by date. One with
 * no message is the panel before anything was sent, not a conversation had.
 */
export function chatList(
  folders: readonly ChatFolder[],
  conversations: Readonly<Record<string, readonly ConversationSummary[]>>,
  now: number,
): ChatList {
  const chats = folders
    .flatMap(({ id, name }) =>
      (conversations[id] ?? []).map(
        (conversation): ListedChat => ({ conversation, workspaceId: id, folderName: folders.length > 1 ? name : undefined }),
      ),
    )
    .filter(({ conversation }) => conversation.messageCount > 0)
    .sort((one, other) => other.conversation.updatedAt - one.conversation.updatedAt);
  const current = chats.filter(({ conversation }) => !conversation.archived);
  const sections = GROUP_ORDER.map((group) => ({
    group,
    chats: current.filter(({ conversation }) => conversationDateGroup(conversation.updatedAt, now) === group),
  }));
  return {
    sections: sections.filter((section) => section.chats.length > 0),
    archived: chats.filter(({ conversation }) => conversation.archived),
  };
}
