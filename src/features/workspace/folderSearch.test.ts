import { describe, expect, it } from "vitest";

import type { WorkspaceIndexEntry } from "../../app/store/indexStore";
import { bestOf, leftOut, MAX_HITS, readinessOf, type SearchedFolder } from "./folderSearch";

const folder = (name: string, state: WorkspaceIndexEntry["state"] = "ready"): SearchedFolder => ({
  id: name.toLowerCase(),
  name,
  index: { snapshot: null, state, error: state === "failed" ? `${name} is unreadable` : null },
});
const hit = (path: string, score: number) => ({ docId: path, path, ranges: [], score, snippet: "", title: path });

describe("a search over several folders", () => {
  it("has the closest match first, whichever folder it is in", () => {
    const found = bestOf([
      { folder: folder("Thesis"), hits: [hit("a.md", 3), hit("b.md", 1)] },
      { folder: folder("Reading"), hits: [hit("a.md", 2)] },
    ]);
    expect(found.map((note) => `${note.folderName} › ${note.hit.path}`)).toEqual(["Thesis › a.md", "Reading › a.md", "Thesis › b.md"]);
  });

  it("names no folder where there is one, and stops at the limit", () => {
    const hits = Array.from({ length: MAX_HITS + 3 }, (_, index) => hit(`${index}.md`, -index));
    const found = bestOf([{ folder: folder("Thesis"), hits }]);
    expect(found).toHaveLength(MAX_HITS);
    expect(found[0].folderName).toBeUndefined();
  });

  it("starts with the first folder that is ready, and says which are left out", () => {
    expect(readinessOf([])).toEqual({ kind: "noFolder" });
    expect(readinessOf([folder("Thesis", "indexing"), folder("Reading", "failed")])).toEqual({ kind: "indexing" });
    expect(readinessOf([folder("Thesis", "failed")])).toEqual({ kind: "failed", error: "Thesis is unreadable" });
    const some = [folder("Thesis"), folder("Reading", "indexing")];
    expect(readinessOf(some)).toEqual({ kind: "ready" });
    expect(leftOut(some)).toBe("Still indexing Reading…");
    expect(leftOut([folder("Thesis"), folder("Reading", "failed")])).toBe("Couldn't search Reading.");
    expect(leftOut([folder("Thesis")])).toBeNull();
  });
});
