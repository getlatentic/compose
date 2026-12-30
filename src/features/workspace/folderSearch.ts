import type { WorkspaceIndexEntry } from "../../app/store/indexStore";
import type { WorkspaceSearchHit } from "../../lib/ipc/indexClient";

export const MAX_HITS = 12;

/** A folder the search covers, and how far its index is. */
export interface SearchedFolder {
  readonly id: string;
  readonly name: string;
  readonly index: WorkspaceIndexEntry;
}

/** A note that was found. Its folder is named where the search covers several. */
export interface FoundNote {
  readonly folderId: string;
  readonly folderName?: string;
  readonly hit: WorkspaceSearchHit;
}

/** The best of what each folder found, with the closest match first. */
export function bestOf(found: readonly { folder: SearchedFolder; hits: readonly WorkspaceSearchHit[] }[]): FoundNote[] {
  return found
    .flatMap(({ folder, hits }) =>
      hits.map((hit): FoundNote => ({ folderId: folder.id, folderName: found.length > 1 ? folder.name : undefined, hit })),
    )
    .sort((one, other) => other.hit.score - one.hit.score)
    .slice(0, MAX_HITS);
}

/** Whether there is anything to search yet. One folder that is ready is enough. */
export type Readiness =
  | { readonly kind: "noFolder" }
  | { readonly kind: "indexing" }
  | { readonly kind: "failed"; readonly error: string | null }
  | { readonly kind: "ready" };

export function readinessOf(folders: readonly SearchedFolder[]): Readiness {
  if (folders.length === 0) return { kind: "noFolder" };
  if (folders.some(({ index }) => index.state === "ready")) return { kind: "ready" };
  const failed = folders.filter(({ index }) => index.state === "failed");
  return failed.length === folders.length ? { kind: "failed", error: failed[0].index.error } : { kind: "indexing" };
}

/** What to say of the folders the results leave out, or nothing. */
export function leftOut(folders: readonly SearchedFolder[]): string | null {
  const missing = folders.filter(({ index }) => index.state !== "ready");
  if (missing.length === 0) return null;
  const names = missing.map(({ name }) => name).join(", ");
  return missing.every(({ index }) => index.state === "failed") ? `Couldn't search ${names}.` : `Still indexing ${names}…`;
}
