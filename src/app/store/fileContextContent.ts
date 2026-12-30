import { readFile } from "../../lib/ipc/filesClient";
import { externalReadFile } from "../../lib/ipc/externalFilesClient";
import { FILE_CONTEXT_INLINE_LIMIT } from "../workspace/prompt";
import type { Workspace, WorkspaceContextItem, WorkspaceFileContextItem } from "../workspace/types";

/** What the open buffer holds, so unsaved edits ride along; else what the disk does. */
async function readItem({ path, workspaceId }: WorkspaceFileContextItem, workspaces: readonly Workspace[]): Promise<string> {
  const isOutside = path.startsWith("/");
  const folder = workspaces.find((item) => (isOutside ? item.kind === "loose" : item.id === workspaceId));
  const open = folder?.fileContents[path]?.content;
  if (open != null) return open;
  const { content } = await (isOutside ? externalReadFile(path) : readFile(workspaceId, path));
  // A longer file is named in the prompt, not put in it: enough is kept to tell.
  return content.slice(0, FILE_CONTEXT_INLINE_LIMIT + 1);
}

/**
 * The content of a chat's attached files, by the item's id, for the budgeted
 * context block (`createPromptWithContext`). One that cannot be read (a spilled
 * paste, a deleted file) is left out, and the prompt names it instead.
 */
export async function collectFileContextContent(
  items: readonly WorkspaceContextItem[],
  workspaces: readonly Workspace[],
): Promise<Map<string, string>> {
  const files = items.filter((item): item is WorkspaceFileContextItem => item.kind === "file");
  const contents = new Map<string, string>();
  await Promise.all(
    files.map(async (item) => {
      const content = await readItem(item, workspaces).catch(() => null);
      if (content !== null) contents.set(item.id, content);
    }),
  );
  return contents;
}
