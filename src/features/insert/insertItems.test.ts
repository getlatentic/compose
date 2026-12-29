import { describe, expect, it } from "vitest";

import { insertItemsFor } from "./insertItems";

const names = (query: string) => insertItemsFor(query).map(({ key }) => key);

describe("insertItemsFor", () => {
  it("has every item for no word", () => {
    expect(names("")).toEqual(["formula", "symbol", "diagram", "table", "code", "divider"]);
  });
  it.each([
    ["ta", ["table"]],
    ["D", ["diagram", "divider"]],
    ["latex", ["formula"]],
    ["math", ["formula", "symbol"]],
    ["zzz", []],
  ])("%s", (query, expected) => expect(names(query)).toEqual(expected));
});
