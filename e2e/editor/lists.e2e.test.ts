import { describe, expect, it } from "vitest";
import { caretToLineEnd, diskAfterSave, visibleOrderedMarkers } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

describe("typing in a list", () => {
  it("Enter continues an ordered list with the next number", async () => {
    const app = await launch({ files: { "List.md": "1. one\n2. two\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToLineEnd(app.page, 2);
    await app.page.keyboard.press("Enter");
    await app.page.keyboard.type("three");

    expect(await visibleOrderedMarkers(app.page)).toEqual(["1.", "2.", "3."]);
    expect(await diskAfterSave(app, "List.md")).toBe("1. one\n2. two\n3. three\n");
  });

  it("Enter on an empty item leaves the list", async () => {
    const app = await launch({ files: { "List.md": "- one\n- two\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToLineEnd(app.page, 2);
    await app.page.keyboard.press("Enter");
    await app.page.keyboard.press("Enter");
    await app.page.keyboard.type("after");

    const disk = await diskAfterSave(app, "List.md");
    expect(disk).toMatch(/^- one\n- two\n\nafter\n?$/);
    expect(disk).not.toMatch(/- after/);
  });

  it("Enter in a task item continues with an unchecked box", async () => {
    const app = await launch({ files: { "Tasks.md": "- [x] done\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToLineEnd(app.page, 1);
    await app.page.keyboard.press("Enter");
    await app.page.keyboard.type("next");

    expect(await diskAfterSave(app, "Tasks.md")).toBe("- [x] done\n- [ ] next\n");
  });

  // Fixed in live-markdown's stacked PRs (test/structure-checker base), which are
  // not on its main and so not in the 0.7.1 Compose ships. Remove `.fails` when the
  // dependency carries the fix: the run will say so by failing.
  it.fails("Tab nests an ordered item and restarts it at 1; Shift-Tab brings it back and renumbers", async () => {
    const app = await launch({ files: { "List.md": "1. one\n2. two\n3. three\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToLineEnd(app.page, 2);
    await app.page.keyboard.press("Tab");

    expect(await diskAfterSave(app, "List.md")).toBe("1. one\n   1. two\n2. three\n");
    expect(await visibleOrderedMarkers(app.page)).toEqual(["1.", "1.", "2."]);

    await app.page.keyboard.press("Shift+Tab");
    expect(await diskAfterSave(app, "List.md")).toBe("1. one\n2. two\n3. three\n");
    expect(await visibleOrderedMarkers(app.page)).toEqual(["1.", "2.", "3."]);
  });

  it("Tab on the first item changes nothing (positive arm: the second item does nest)", async () => {
    const app = await launch({ files: { "List.md": "- one\n- two\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToLineEnd(app.page, 1);
    await app.page.keyboard.press("Tab");
    expect(await diskAfterSave(app, "List.md")).toBe("- one\n- two\n");

    await caretToLineEnd(app.page, 2);
    await app.page.keyboard.press("Tab");
    expect(await diskAfterSave(app, "List.md")).toBe("- one\n  - two\n");
  });

  // Same cause as the Tab test above (live-markdown PR #55, not on main).
  async function enterAfterQuote(source: string, line: number): Promise<string> {
    const app = await launch({ files: { "Quote.md": source } });
    await app.page.waitForSelector(".cm-content");
    await caretToLineEnd(app.page, line);
    await app.page.keyboard.press("Enter");
    await app.page.keyboard.type("more");
    return diskAfterSave(app, "Quote.md");
  }

  it("Enter in a quote under an item's text keeps the quote going", async () => {
    expect(await enterAfterQuote("- item\n  > quoted\n", 2)).toBe("- item\n  > quoted\n  > more\n");
  });

  // Fails on live-markdown 0.7.1, which starts a new item outside the quote.
  it.fails("Enter in an item whose text is a quote keeps the quote going", async () => {
    expect(await enterAfterQuote("- > quoted\n", 1)).toBe("- > quoted\n  > more\n");
  });
});
