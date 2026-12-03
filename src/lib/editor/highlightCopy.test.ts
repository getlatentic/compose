import { lstatSync, readdirSync, readFileSync, realpathSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, it } from "vitest";

function isSymlink(path: string): boolean {
  try {
    return lstatSync(path).isSymbolicLink();
  } catch {
    return false;
  }
}

/**
 * Compose replaces `@lezer/highlight` with `@latentic/lezer-highlight`
 * (`pnpm.overrides` in package.json), which highlights the visible range of a
 * long note without walking everything above it. Every installed package must
 * reach that one copy: a second copy keeps its own rule table, the grammars'
 * rules are invisible to it, and code blocks render uncoloured without any
 * error.
 */
it("every importer of @lezer/highlight shares the one replacement copy", () => {
  const store = fileURLToPath(new URL("../../../node_modules/.pnpm/", import.meta.url));
  const copies = new Set<string>();
  let importers = 0;
  for (const entry of readdirSync(store)) {
    // A dependency is a symlink; a real directory here is a package's own
    // store entry, which can outlive the last package that used it.
    const link = join(store, entry, "node_modules/@lezer/highlight");
    if (!isSymlink(link)) continue;
    copies.add(realpathSync(link));
    importers++;
  }

  expect(importers).toBeGreaterThan(0);
  expect(copies.size).toBe(1);
  const [copy] = copies;
  const { name } = JSON.parse(readFileSync(join(copy, "package.json"), "utf8"));
  expect(name).toBe("@latentic/lezer-highlight");
});
