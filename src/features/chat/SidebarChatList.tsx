import { useMemo } from "react";

import { useWorkspaceStore } from "../../app/workspaceStore";
import { useFolderNames } from "../workspace/useFolderNames";
import { ConversationListRow } from "./ConversationListRow";
import { chatList, type ListedChat } from "./conversationView";
import { useConversationRowActions } from "./useConversationRowActions";

/**
 * The sidebar Chat tab's conversation list, of every folder the window shows.
 * Two zones:
 *  - **Active** at the top, grouped into date sections (Today / Yesterday /
 *    Last 7 days / Older) — the normal browse surface.
 *  - **Archived** in a collapsed `<details>` at the bottom, so a chat put aside
 *    can still be found.
 */
export function SidebarChatList() {
  const folders = useFolderNames();
  const conversations = useWorkspaceStore((state) => state.conversations);
  const { sections, archived } = useMemo(() => chatList(folders, conversations, Date.now()), [folders, conversations]);

  if (sections.length === 0 && archived.length === 0) {
    return (
      <div className="sidebar-chat__empty">
        <p>No conversations yet.</p>
        <p>Start one with “New chat”.</p>
      </div>
    );
  }

  return (
    <div className="sidebar-chat" aria-label="Conversations">
      {sections.map(({ group, chats }) => (
        <section key={group} className="sidebar-chat__section">
          <h4 className="sidebar-chat__section-title">{group}</h4>
          <ChatRows chats={chats} />
        </section>
      ))}
      {archived.length > 0 ? (
        <details className="sidebar-chat__archived">
          <summary className="sidebar-chat__section-title">Archived ({archived.length})</summary>
          <ChatRows chats={archived} />
        </details>
      ) : null}
    </div>
  );
}

function ChatRows({ chats }: { chats: readonly ListedChat[] }) {
  const open = useWorkspaceStore((state) => state.openConversationFromSidebar);
  const actionsFor = useConversationRowActions();
  return (
    <ul className="sidebar-chat__list">
      {chats.map((chat) => (
        <ConversationListRow
          key={chat.conversation.conversationId}
          chat={chat}
          onOpen={open}
          actions={actionsFor(chat)}
        />
      ))}
    </ul>
  );
}
