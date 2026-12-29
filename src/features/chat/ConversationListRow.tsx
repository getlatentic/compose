import { useCallback } from "react";

import { ConversationActionsMenu, type ConversationActions } from "./ConversationActionsMenu";
import type { ListedChat } from "./conversationView";

/**
 * One row in the sidebar Chat tab's conversation list: the conversation title
 * (the truncated first user message, one line with ellipsis) and, where the
 * window shows several folders, the one it is kept in. The per-conversation ⋮
 * actions menu shows on the trailing edge on HOVER / focus / when the menu is
 * open; there is no per-row time, as the date groups already place each chat.
 *
 * The actions' visibility swap is CSS-only (see `.conv-row`).
 */
export function ConversationListRow({
  chat: { conversation, folderName, workspaceId },
  onOpen,
  actions,
}: {
  chat: ListedChat;
  onOpen: (conversationId: string, workspaceId: string) => void;
  actions: ConversationActions;
}) {
  const { conversationId } = conversation;
  const open = useCallback(() => onOpen(conversationId, workspaceId), [onOpen, conversationId, workspaceId]);
  return (
    <li className="conv-row">
      <button type="button" className="conv-row__main" onClick={open}>
        <span className="conv-row__title">{conversation.title}</span>
        {folderName ? <span className="conv-row__folder">{folderName}</span> : null}
      </button>
      <span className="conv-row__actions">
        <ConversationActionsMenu archived={conversation.archived} actions={actions} align="end" />
      </span>
    </li>
  );
}
