import { beforeEach, describe, expect, it } from "vitest";
import {
  _resetFallbackForTests,
  createFile,
  deleteFile,
  readFile,
  renameFile,
  scanWorkspace,
} from "./filesClient";

const workspaceId = "workspace-test";

beforeEach(() => {
  _resetFallbackForTests();
});

describe("filesClient browser fallback", () => {
  it("scan returns the seeded files for a new workspace", async () => {
    const entries = await scanWorkspace(workspaceId);
    expect(entries.length).toBeGreaterThan(0);
    expect(entries.every((entry) => entry.relativePath.endsWith(".md"))).toBe(true);
    expect(entries).toEqual(
      [...entries].sort((a, b) => a.relativePath.localeCompare(b.relativePath)),
    );
  });

  it("create rejects when a file with the same path already exists", async () => {
    await createFile(workspaceId, "notes/new.md", "# New");
    await expect(createFile(workspaceId, "notes/new.md", "# Dup")).rejects.toThrow();
  });

  it("rename moves the file and preserves its content", async () => {
    await createFile(workspaceId, "notes/source.md", "# Source");
    await renameFile(workspaceId, "notes/source.md", "notes/renamed.md");

    await expect(readFile(workspaceId, "notes/source.md")).rejects.toThrow();
    const renamed = await readFile(workspaceId, "notes/renamed.md");
    expect(renamed.content).toBe("# Source");
  });

  it("delete removes the file from the workspace", async () => {
    await createFile(workspaceId, "notes/tmp.md", "# Tmp");
    await deleteFile(workspaceId, "notes/tmp.md");
    await expect(readFile(workspaceId, "notes/tmp.md")).rejects.toThrow();
  });
});
