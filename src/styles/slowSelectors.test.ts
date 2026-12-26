import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import postcss from "postcss";
import { preprocessCSS, resolveConfig } from "vite";
import { expect, it } from "vitest";

const GLOBAL = fileURLToPath(new URL("./global.scss", import.meta.url));

/** A position among siblings with no class or tag, inside `:has()`, as in
 *  `:has(:nth-child(2):last-child)`. */
const COUNTS_ANY_SIBLINGS = /:has\(([^()]*[\s(>+~])?:(nth|first|last|only)-/;

// WebKit checks such a rule against every sibling of every element added
// anywhere in the page: a line of 4,000 styled words took 775ms to put in, and
// 35ms without the rules.
it("no rule counts the siblings of any element whatever", async () => {
  const config = await resolveConfig({ logLevel: "silent" }, "build");
  const { code } = await preprocessCSS(readFileSync(GLOBAL, "utf8"), GLOBAL, config);
  const slow: string[] = [];
  postcss.parse(code).walkRules((rule) => void slow.push(...rule.selectors.filter((selector) => COUNTS_ANY_SIBLINGS.test(selector))));
  expect(code).toContain(".cds--btn");
  expect(slow).toEqual([]);
}, 60_000);
