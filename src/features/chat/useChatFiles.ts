import { useMemo } from "react";

import { selectChatWorkspace, selectFocusedWorkspace } from "../../app/store/activeWorkspace";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { fileProblems, type ChatFile, type FileProblem } from "../../app/workspace/chatFiles";

/** The file the editor shows, which the chat can be given: a note of a folder,
 *  or an external file by its full path. */
export function useOpenFile(): ChatFile | null {
  const path = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.activeFilePath ?? "");
  const workspaceId = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.id ?? "");
  return useMemo(() => (path ? { path, workspaceId } : null), [path, workspaceId]);
}

/** The attached files the agent may not get at. Read as one key, so a scan that
 *  changes none of them draws nothing again. */
export function useFileProblems(): Record<string, FileProblem> {
  const key = useWorkspaceStore((state) => {
    const chat = selectChatWorkspace(state);
    return chat ? JSON.stringify(fileProblems(chat.chatThread.contextItems, chat.id, state)) : "{}";
  });
  return useMemo(() => JSON.parse(key) as Record<string, FileProblem>, [key]);
}
