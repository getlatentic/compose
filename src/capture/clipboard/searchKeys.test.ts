import { describe, expect, it } from "vitest";

import { searchKeyIntent } from "./searchKeys";

const press = (key: string, over: { shiftKey?: boolean; metaKey?: boolean } = {}) => ({ key, shiftKey: false, metaKey: false, ...over });

describe("searchKeyIntent", () => {
  it("moves down and up, extending the pick with shift", () => {
    expect(searchKeyIntent(press("ArrowDown"), 0)).toEqual({ kind: "move", step: 1, extend: false });
    expect(searchKeyIntent(press("ArrowUp", { shiftKey: true }), 0)).toEqual({ kind: "move", step: -1, extend: true });
  });

  it("uses what is picked on Return", () => {
    expect(searchKeyIntent(press("Enter"), 2)).toEqual({ kind: "use" });
  });

  it("does nothing on Return with nothing picked, or with ⌘", () => {
    expect(searchKeyIntent(press("Enter"), 0)).toBeNull();
    expect(searchKeyIntent(press("Enter", { metaKey: true }), 2)).toBeNull();
  });

  it("ignores other keys", () => {
    expect(searchKeyIntent(press("a"), 1)).toBeNull();
  });
});
