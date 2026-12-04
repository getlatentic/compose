import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";

/**
 * Compose replaces `@lezer/highlight` with `@latentic/lezer-highlight`
 * (`pnpm.overrides` in package.json), which highlights the visible range of a
 * long note without walking everything above it. A package may also depend on
 * the fork by its own name. Every installed package must reach one copy: a
 * second copy keeps its own rule table, the grammars' rules are invisible to
 * it, and code blocks render uncoloured without any error.
 *
 * The walk starts at each importer pnpm installed and follows what Node would
 * resolve: from a package, every `node_modules` directory above it, up to the
 * repository root. Store entries nothing reaches are never read.
 */
const NAMES = new Set(["@lezer/highlight", "@latentic/lezer-highlight"]);

/** The importer directories pnpm installed, or null when there is no install. */
function installedImporters(root: string): string[] | null {
  const file = join(root, "node_modules/.pnpm/lock.yaml");
  if (!existsSync(file)) return null;
  const section = readFileSync(file, "utf8").split(/^importers:\s*$/m)[1]?.split(/^\S/m)[0] ?? "";
  // An importer key is one line: `name:` before its block, or `name: {}`
  // when it has no dependencies.
  return [...section.matchAll(/^ {2}(['"]?)([^'"\s][^'"\n]*?)\1:(?: \{\})?[ \t]*$/gm)].map((match) => join(root, match[2]));
}

/** The packages in one `node_modules` directory, by name. */
function packagesIn(dir: string): string[] {
  const names: string[] = [];
  for (const entry of readdirSync(dir)) {
    if (entry.startsWith(".")) continue;
    if (!entry.startsWith("@")) names.push(entry);
    else for (const scoped of readdirSync(join(dir, entry))) names.push(`${entry}/${scoped}`);
  }
  return names;
}

/** Every `node_modules` directory a package at `dir` resolves from, nearest
 *  first. Inside the repository that is every one up to the root. Outside it
 *  (a global store, a linked checkout) it is the package's own and the one
 *  holding it, if any: the directories above belong to someone else. */
function resolutionDirs(dir: string, root: string): string[] {
  if (relative(root, dir).startsWith("..")) {
    const parts = dir.split(sep);
    const holder = parts.lastIndexOf("node_modules");
    const own = join(dir, "node_modules");
    return holder < 0 ? [own] : [own, parts.slice(0, holder + 1).join(sep)];
  }
  const dirs: string[] = [];
  for (let at = dir; ; at = dirname(at)) {
    dirs.push(basename(at) === "node_modules" ? at : join(at, "node_modules"));
    if (at === root || at === dirname(at)) return dirs;
  }
}

interface Copies {
  installed: boolean;
  /** Each copy's real directory and package name. */
  copies: Map<string, string>;
  /** Highlighter links that point nowhere. */
  broken: string[];
}

function highlightCopies(repository: string): Copies {
  // Packages are compared by real path, so the root must be one too.
  const root = realpathSync(repository);
  const copies = new Map<string, string>();
  const broken: string[] = [];
  const importers = installedImporters(root);
  const queue = (importers ?? []).map((importer) => join(importer, "node_modules"));
  const readDirs = new Set<string>();
  const reachedPackages = new Set<string>();
  for (let dir = queue.pop(); dir !== undefined; dir = queue.pop()) {
    if (readDirs.has(dir) || !existsSync(dir)) continue;
    readDirs.add(dir);
    for (const name of packagesIn(dir)) {
      const path = join(dir, ...name.split("/"));
      let real: string;
      try {
        real = realpathSync(path);
      } catch {
        if (NAMES.has(name)) broken.push(path);
        continue;
      }
      if (NAMES.has(name) && !copies.has(real)) copies.set(real, JSON.parse(readFileSync(join(real, "package.json"), "utf8")).name);
      if (reachedPackages.has(real)) continue;
      reachedPackages.add(real);
      queue.push(...resolutionDirs(real, root));
    }
  }
  return { installed: importers !== null, copies, broken };
}

function expectOneFork({ installed, copies, broken }: Copies): void {
  expect(installed, "node_modules/.pnpm/lock.yaml exists").toBe(true);
  expect(broken, "broken links to the highlighter").toEqual([]);
  expect([...copies.values()], [...copies.keys()].join("\n")).toEqual(["@latentic/lezer-highlight"]);
}

it("every importer of the highlighter shares the one replacement copy", () => {
  expectOneFork(highlightCopies(fileURLToPath(new URL("../../..", import.meta.url))));
});

describe("the highlighter check, on install layouts built in a temporary directory", () => {
  let base = "";
  let root = "";
  afterEach(() => rmSync(base, { recursive: true, force: true }));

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

  /** The fork in the store, reached by Compose directly and through
   *  `@codemirror/language`, as the override installs it. */
  function install(): string {
    base = mkdtempSync(join(tmpdir(), "highlight-"));
    root = join(base, "repo");
    const store = join(root, "node_modules/.pnpm");
    const fork = pkg(join(store, "@latentic+lezer-highlight@1.0.1/node_modules/@latentic/lezer-highlight"), "@latentic/lezer-highlight");
    const language = pkg(join(store, "@codemirror+language@6.0.0/node_modules/@codemirror/language"), "@codemirror/language");
    link(fork, join(store, "@codemirror+language@6.0.0/node_modules/@lezer/highlight"));
    link(fork, join(root, "node_modules/@lezer/highlight"));
    link(language, join(root, "node_modules/@codemirror/language"));
    lockfile([".:\n    dependencies:\n      x:\n        specifier: ^1.0.0"]);
    return store;
  }

  /** Writes pnpm's lockfile with these importer entries. */
  function lockfile(entries: string[]): void {
    const body = entries.map((entry) => `  ${entry}`).join("\n\n");
    writeFileSync(join(root, "node_modules/.pnpm/lock.yaml"), `lockfileVersion: '9.0'\n\nimporters:\n\n${body}\n\npackages: {}\n`);
  }

  /** A store package `name` that Compose depends on; returns the directory
   *  its own dependencies are linked in. */
  function dependency(store: string, name: string): string {
    const dir = pkg(join(store, `${name}@1.0.0/node_modules/${name}`), name);
    link(dir, join(root, "node_modules", name));
    return join(store, `${name}@1.0.0/node_modules`);
  }

  it("passes when every importer reaches the fork", () => {
    install();
    expectOneFork(highlightCopies(root));
  });

  it("fails on a single upstream copy, as when the override is removed", () => {
    const store = install();
    rmSync(join(store, "@latentic+lezer-highlight@1.0.1"), { recursive: true });
    rmSync(join(store, "@codemirror+language@6.0.0/node_modules/@lezer/highlight"));
    rmSync(join(root, "node_modules/@lezer/highlight"));
    const upstream = pkg(join(store, "@lezer+highlight@1.2.5/node_modules/@lezer/highlight"), "@lezer/highlight");
    link(upstream, join(store, "@codemirror+language@6.0.0/node_modules/@lezer/highlight"));
    link(upstream, join(root, "node_modules/@lezer/highlight"));
    expect(() => expectOneFork(highlightCopies(root))).toThrow();
  });

  it("fails on a second copy installed as a real directory inside a dependency", () => {
    const store = install();
    pkg(join(dependency(store, "some-lib"), "@lezer/highlight"), "@lezer/highlight");
    expect(() => expectOneFork(highlightCopies(root))).toThrow();
  });

  it("fails on a dependency that reaches the fork by name at another version", () => {
    const store = install();
    const other = pkg(join(store, "@latentic+lezer-highlight@1.0.0/node_modules/@latentic/lezer-highlight"), "@latentic/lezer-highlight");
    link(other, join(dependency(store, "other-lib"), "@latentic/lezer-highlight"));
    expect(() => expectOneFork(highlightCopies(root))).toThrow();
  });

  it("fails on a copy two dependencies deep", () => {
    const store = install();
    const inner = pkg(join(store, "inner-lib@1.0.0/node_modules/inner-lib"), "inner-lib");
    link(inner, join(dependency(store, "outer-lib"), "inner-lib"));
    pkg(join(inner, "node_modules/@lezer/highlight"), "@lezer/highlight");
    expect(() => expectOneFork(highlightCopies(root))).toThrow();
  });

  it("fails on a copy a store package resolves from the hoisted directory", () => {
    install();
    pkg(join(root, "node_modules/.pnpm/node_modules/@latentic/lezer-highlight"), "@latentic/lezer-highlight");
    expect(() => expectOneFork(highlightCopies(root))).toThrow();
  });

  it("fails on a highlighter link that points nowhere", () => {
    const store = install();
    link(join(store, "gone@1.0.0/node_modules/@lezer/highlight"), join(dependency(store, "broken-lib"), "@lezer/highlight"));
    expect(() => expectOneFork(highlightCopies(root))).toThrow(/broken links/);
  });

  it("ignores a dangling link to anything else", () => {
    const store = install();
    link(join(store, "gone@1.0.0/node_modules/gone"), join(root, "node_modules/gone"));
    expectOneFork(highlightCopies(root));
  });

  it("ignores a stale store entry that no importer reaches", () => {
    const store = install();
    const stale = pkg(join(store, "@lezer+highlight@1.2.3/node_modules/@lezer/highlight"), "@lezer/highlight");
    link(stale, join(store, "old-lib@1.0.0/node_modules/@lezer/highlight"));
    expectOneFork(highlightCopies(root));
  });

  it("ignores node_modules above the repository", () => {
    install();
    pkg(join(base, "node_modules/@lezer/highlight"), "@lezer/highlight");
    expectOneFork(highlightCopies(root));
  });

  it("fails when nothing reaches a highlighter", () => {
    install();
    rmSync(join(root, "node_modules/@lezer"), { recursive: true });
    rmSync(join(root, "node_modules/@codemirror"), { recursive: true });
    expect(() => expectOneFork(highlightCopies(root))).toThrow();
  });

  it("fails when the install has no lockfile", () => {
    install();
    rmSync(join(root, "node_modules/.pnpm/lock.yaml"));
    expect(() => expectOneFork(highlightCopies(root))).toThrow(/lock\.yaml/);
  });

  it("reads every importer after one pnpm writes on one line as `name: {}`", () => {
    install();
    pkg(join(root, "docs/node_modules/@lezer/highlight"), "@lezer/highlight");
    lockfile([".: {}", "docs:\n    dependencies:\n      x:\n        specifier: ^1.0.0"]);
    expect(highlightCopies(root).copies.size).toBe(2);
  });

  it("follows a package whose real path is outside the repository", () => {
    install();
    const outside = join(base, "global-store");
    const language = pkg(join(outside, "@codemirror+language@6.0.0/node_modules/@codemirror/language"), "@codemirror/language");
    pkg(join(outside, "@codemirror+language@6.0.0/node_modules/@lezer/highlight"), "@lezer/highlight");
    rmSync(join(root, "node_modules/@codemirror/language"));
    link(language, join(root, "node_modules/@codemirror/language"));
    expect(() => expectOneFork(highlightCopies(root))).toThrow();
  });

  it("does not read node_modules above a package outside the repository", () => {
    install();
    const linked = pkg(join(base, "sibling-repo"), "sibling");
    pkg(join(base, "node_modules/@lezer/highlight"), "@lezer/highlight");
    link(linked, join(root, "node_modules/sibling"));
    expectOneFork(highlightCopies(root));
  });
});
