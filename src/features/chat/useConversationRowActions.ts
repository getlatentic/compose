import { useCallback } from "react";

import { useWorkspaceStore } from "../../app/workspaceStore";
import { reportExportResult } from "../../lib/export/documentExport";
import { exportMarkdownFile } from "../../lib/export/markdownExport";
import { showToast } from "../toast/toastStore";
import { conversationToMarkdown } from "../../lib/export/conversationMarkdown";
import { readConversation } from "../../lib/ipc/conversationsClient";
import { useTextPrompt } from "../dialogs/TextPromptProvider";
import { useConfirm } from "../dialogs/ConfirmProvider";
import type { ConversationActions } from "./ConversationActionsMenu";
import type { ListedChat } from "./conversationView";

/**
 * Builds the per-conversation {@link ConversationActions} (rename / duplicate /
 * export / archive / delete) for any conversation row, wired straight to the
 * store. Extracted from {@link ChatPanel} so the sidebar Chat tab and any other
 * surface that lists conversations share one implementation rather than
 * re-deriving the export/rename plumbing.
 *
 * Export prefers the live thread when the target conversation is the open one,
 * else loads the persisted snapshot — so exporting a background conversation
 * never switches which one is open.
 */
export function useConversationRowActions(): (
  chat: ListedChat,
) => ConversationActions {
  const renameConversation = useWorkspaceStore((state) => state.renameConversation);
  const duplicateConversation = useWorkspaceStore((state) => state.duplicateConversation);
  const archiveConversation = useWorkspaceStore((state) => state.archiveConversation);
  const deleteConversation = useWorkspaceStore((state) => state.deleteConversation);
  const promptText = useTextPrompt();
  const confirm = useConfirm();

  return useCallback(
    ({ conversation, workspaceId }: ListedChat): ConversationActions => ({
      onRename: () => {
        void (async () => {
          const next = await promptText({
            title: "Rename conversation",
            defaultValue: conversation.title ?? "",
            submitLabel: "Rename",
          });
          if (next) {
            void renameConversation(conversation.conversationId, next, workspaceId);
          }
        })();
      },
      onDuplicate: () => void duplicateConversation(conversation.conversationId, workspaceId),
      onExport: () => {
        void (async () => {
          const confirmed = await confirm({
            title: "Export conversation",
            message: `Export “${conversation.title}” as a Markdown file?`,
            confirmLabel: "Export",
          });
          if (!confirmed) {
            return;
          }
          const snapshot = await readConversation(
            workspaceId,
            conversation.conversationId,
          ).catch(() => null);
          if (!snapshot) {
            return;
          }
          reportExportResult(
            await exportMarkdownFile({
            filePath: conversation.title || "conversation",
            markdown: conversationToMarkdown(conversation.title, snapshot.messages),
          }),
            showToast,
          );
        })();
      },
      onArchive: () =>
        void archiveConversation(conversation.conversationId, !conversation.archived, workspaceId),
      onDelete: () => void deleteConversation(conversation.conversationId, workspaceId),
    }),
    [
      archiveConversation,
      confirm,
      deleteConversation,
      duplicateConversation,
      promptText,
      renameConversation,
    ],
  );
}
