import type { WorkspaceFileEntry } from "./fileTreeTypes";
import { buildTree, flatten, type TreeNode } from "./treeModel";

/** A folder of the window, as the tree shows it. */
export interface ShownFolder {
  readonly id: string;
  readonly name: string;
  /** Where it is on disk. */
  readonly path: string;
  readonly files: WorkspaceFileEntry[];
  readonly folders: string[];
  readonly scan: "scanning" | "failed" | "done";
}

/** One line of the tree: a shown folder's name, a note or folder in it, or
 *  what there is to say when it has none. */
export type TreeRow =
  | { readonly kind: "name"; readonly folder: ShownFolder }
  | { readonly kind: "node"; readonly folder: ShownFolder; readonly node: TreeNode }
  | { readonly kind: "empty"; readonly folder: ShownFolder };

/** What is open, by {@link placeKey}. */
export type OpenFolders = ReadonlySet<string>;

/** A path in one of the shown folders, as a key. */
export const placeKey = (folderId: string, path: string) => `${folderId}\n${path}`;

/** Stable, so opening and closing reorders rows by identity rather than index. */
export function rowKey(row: TreeRow): string {
  return row.kind === "node" ? `${row.node.type}:${placeKey(row.folder.id, row.node.path)}` : `${row.kind}:${row.folder.id}`;
}

const nodes = new WeakMap<ShownFolder, TreeNode[]>();

function nodesOf(folder: ShownFolder): TreeNode[] {
  const known = nodes.get(folder);
  if (known) return known;
  const built = buildTree(folder.files, folder.folders);
  nodes.set(folder, built);
  return built;
}

/** The rows of the tree. A folder shown alone goes without its name, which the
 *  switcher above has; `folded` are the ones shown as their name only. */
export function treeRows(shown: readonly ShownFolder[], open: OpenFolders, folded: OpenFolders): TreeRow[] {
  return shown.flatMap((folder): TreeRow[] => {
    const inside = folded.has(folder.id) && shown.length > 1 ? [] : rowsInside(folder, open);
    return shown.length > 1 ? [{ kind: "name", folder }, ...inside] : inside;
  });
}

function rowsInside(folder: ShownFolder, open: OpenFolders): TreeRow[] {
  const prefix = placeKey(folder.id, "");
  const openHere = new Set([...open].filter((key) => key.startsWith(prefix)).map((key) => key.slice(prefix.length)));
  const rows = flatten(nodesOf(folder), openHere).map((node): TreeRow => ({ kind: "node", folder, node }));
  return rows.length > 0 ? rows : [{ kind: "empty", folder }];
}
