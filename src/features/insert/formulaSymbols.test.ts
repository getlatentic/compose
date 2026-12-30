import { describe, expect, it } from "vitest";

import { SYMBOL_GROUPS, withSymbol } from "./formulaSymbols";

const put = (marked: string, typed: string) => {
  const from = marked.indexOf("[");
  const to = marked.indexOf("]") - 1;
  const next = withSymbol({ text: marked.replace(/[[\]]/g, ""), from, to }, typed);
  return `${next.text.slice(0, next.from)}‸${next.text.slice(next.to)}`;
};

describe("withSymbol", () => {
  it.each([
    ["at a caret", "a[]b", "\\pi |", "a\\pi ‸b"],
    ["in the shape's first gap", "[]", "\\frac{|}{}", "\\frac{‸}{}"],
    ["around what is selected", "x+[y]", "\\sqrt{|}", "x+\\sqrt{y‸}"],
    ["apart from a command", "\\pi[]", "\\times |", "\\pi\\times ‸"],
    ["apart from a command a letter would join", "\\pi[]", "x|", "\\pi x‸"],
  ])("goes %s", (_where, before, typed, after) => expect(put(before, typed)).toBe(after));
});

describe("the symbols", () => {
  const symbols = SYMBOL_GROUPS.flatMap((group) => group.symbols);
  it("have a name each", () => expect(new Set(symbols.map(({ name }) => name)).size).toBe(symbols.length));
});
