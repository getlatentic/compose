import type { EditGuard, RunFolder } from "../../lib/ipc/harnessRunClient";
import { isOutside, type ChatFile } from "./chatFiles";
import type { Workspace, WorkspaceContextItem } from "./types";

/**
 * The folders one agent run works in, and what each note is called there. With
 * several, the agent works in a folder that holds a copy of each under its name,
 * so a note is "Reading notes/Survey.md" to it.
 */

/** What becomes of the changes a run makes: kept as the agent made them in the
 *  user's own files, waiting for the user, put in their files once the run ends,
 *  or none, as the run may only read. */
export type Landing = "inPlace" | "proposed" | "applied" | "none";

export interface RunPlan {
  /** Empty for a run over the chat's own folder alone. */
  readonly folders: readonly RunFolder[];
  readonly editGuard: EditGuard;
  readonly landing: Landing;
}

const LANDING: Record<EditGuard, Landing> = { none: "none", snapshot: "inPlace", clone: "proposed" };

/** A run as the user's settings `ask` for it, over what the window shows. */
export function planRun(window: { folderIds: readonly string[]; workspaces: readonly Workspace[] }, asked: EditGuard): RunPlan {
  const folders = runFolders(window);
  if (folders.length === 0) return { folders, editGuard: asked, landing: LANDING[asked] };
  return { folders, editGuard: "clone", landing: asked === "snapshot" ? "applied" : LANDING[asked] };
}

function runFolders(window: { folderIds: readonly string[]; workspaces: readonly Workspace[] }): RunFolder[] {
  if (window.folderIds.length < 2) return [];
  const taken = new Set<string>();
  return window.folderIds.flatMap((workspaceId) => {
    const workspace = window.workspaces.find((item) => item.id === workspaceId);
    return workspace ? [{ workspaceId, name: freeName(workspace.name, taken) }] : [];
  });
}

/** A name one folder on disk can have, unlike those `taken`, which it joins. */
function freeName(name: string, taken: Set<string>): string {
  const plain = name.replace(/[/\\:]/g, "-").trim().replace(/^\.+/, "") || "Folder";
  let free = plain;
  // A Mac disk holds "Notes" and "notes" as one, and "é" however it is written.
  const onDisk = (each: string) => each.normalize("NFC").toLowerCase();
  for (let n = 2; taken.has(onDisk(free)); n += 1) free = `${plain} ${n}`;
  taken.add(onDisk(free));
  return free;
}

/** What the agent of a run calls a file, or null for one the run does not reach. */
export function nameInRun(folders: readonly RunFolder[], chatFolderId: string, { workspaceId, path }: ChatFile): string | null {
  if (isOutside(path)) return path;
  if (folders.length === 0) return workspaceId === chatFolderId ? path : null;
  const folder = folders.find((item) => item.workspaceId === workspaceId);
  return folder ? `${folder.name}/${path}` : null;
}

/** A chat's context for one run: what the run reaches, by the agent's names. */
export function contextInRun(
  items: readonly WorkspaceContextItem[],
  folders: readonly RunFolder[],
  chatFolderId: string,
): WorkspaceContextItem[] {
  return items.flatMap((item): WorkspaceContextItem[] => {
    const path = nameInRun(folders, chatFolderId, item);
    if (path === null) return [];
    return [item.kind === "comment" ? { ...item, path, filePath: path } : { ...item, path }];
  });
}

/** The prompt, after how the folders are laid out where there are several. */
export function withFolders(prompt: string, folders: readonly RunFolder[]): string {
  if (folders.length === 0) return prompt;
  const names = folders.map(({ name }) => `\`${name}\``).join(", ");
  return `The user has ${folders.length} folders of notes open. Your working directory holds each as a folder: ${names}. Start every path with the folder it is in.\n\n${prompt}`;
}
