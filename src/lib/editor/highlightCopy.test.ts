import { existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";

/**
 * Compose replaces `@lezer/highlight` with `@latentic/lezer-highlight`
 * (`pnpm.overrides` in package.json), which highlights the visible range of a
 * long note without walking everything above it. A package may also depend on
 * the fork by its own name. Every installed package must reach one copy: a
 * second copy keeps its own rule table, the grammars' rules are invisible to
 * it, and code blocks render uncoloured without any error.
 */
const NAMES = ["@lezer/highlight", "@latentic/lezer-highlight"];

/** The store entries that are the highlighter packages themselves. */
const isOwnEntry = (entry: string): boolean => entry.startsWith("@lezer+highlight@") || entry.startsWith("@latentic+lezer-highlight@");

function isLink(path: string): boolean {
  try {
    return lstatSync(path).isSymbolicLink();
  } catch {
    return false;
  }
}

interface Copies {
  /** Each copy's directory and package name. */
  names: Map<string, string>;
  /** Links to a highlighter found in the store. */
  fromStore: number;
}

function highlightCopies(root: string): Copies {
  const names = new Map<string, string>();
  let fromStore = 0;
  const count = (path: string): void => {
    const dir = realpathSync(path);
    if (!names.has(dir)) names.set(dir, JSON.parse(readFileSync(join(dir, "package.json"), "utf8")).name);
  };
  const store = join(root, "node_modules/.pnpm");
  for (const entry of existsSync(store) ? readdirSync(store) : []) {
    if (isOwnEntry(entry)) continue;
    for (const name of NAMES) {
      const path = join(store, entry, "node_modules", name);
      // A link is the usual dependency; a real directory is a copy of its own.
      if (existsSync(path) || isLink(path)) {
        count(path);
        fromStore++;
      }
    }
  }
  // Compose itself links its own dependencies outside the store.
  for (const name of NAMES) {
    const path = join(root, "node_modules", name);
    if (existsSync(path)) count(path);
  }
  return { names, fromStore };
}

function expectOneFork({ names, fromStore }: Copies): void {
  expect(fromStore, "links to the highlighter in the store").toBeGreaterThan(0);
  expect([...names.values()], [...names.keys()].join("\n")).toEqual(["@latentic/lezer-highlight"]);
}

it("every importer of the highlighter shares the one replacement copy", () => {
  expectOneFork(highlightCopies(fileURLToPath(new URL("../../..", import.meta.url))));
});

describe("the highlighter check, on install layouts built in a temporary directory", () => {
  let root = "";
  afterEach(() => rmSync(root, { recursive: true, force: true }));

  function pkg(dir: string, name: string): string {
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "package.json"), JSON.stringify({ name }));
    return dir;
  }

  function link(target: string, path: string): void {
    mkdirSync(join(path, ".."), { recursive: true });
    // A junction needs no privileges on Windows; elsewhere the type is ignored.
    symlinkSync(target, path, "junction");
  }

  /** The fork in the store, linked from one store package and from Compose. */
  function install(): string {
    root = mkdtempSync(join(tmpdir(), "highlight-"));
    const store = join(root, "node_modules/.pnpm");
    const fork = pkg(join(store, "@latentic+lezer-highlight@1.0.1/node_modules/@latentic/lezer-highlight"), "@latentic/lezer-highlight");
    link(fork, join(store, "@codemirror+language@6.0.0/node_modules/@lezer/highlight"));
    link(fork, join(root, "node_modules/@lezer/highlight"));
    return store;
  }

  it("passes when every importer reaches the fork", () => {
    install();
    expectOneFork(highlightCopies(root));
  });

  it("fails on a second copy installed as a real directory", () => {
    const store = install();
    pkg(join(store, "some-lib@1.0.0/node_modules/@lezer/highlight"), "@lezer/highlight");
    expect(() => expectOneFork(highlightCopies(root))).toThrow();
  });

  it("fails on a package that depends on the fork by name at another version", () => {
    const store = install();
    const other = pkg(join(store, "@latentic+lezer-highlight@1.0.0/node_modules/@latentic/lezer-highlight"), "@latentic/lezer-highlight");
    link(other, join(store, "other-lib@1.0.0/node_modules/@latentic/lezer-highlight"));
    expect(() => expectOneFork(highlightCopies(root))).toThrow();
  });

  it("fails when the store links no highlighter, even if Compose's own link is fine", () => {
    install();
    rmSync(join(root, "node_modules/.pnpm/@codemirror+language@6.0.0"), { recursive: true });
    expect(() => expectOneFork(highlightCopies(root))).toThrow(/links to the highlighter in the store/);
  });
});
