import { describe, expect, it } from "vitest";
import type { ComposeApp } from "../support/app";
import { caretToDocEnd, diskAfterSave, editor } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

async function open(note: string): Promise<ComposeApp> {
  const app = await launch({ files: { "Doc.md": note } });
  await app.page.waitForSelector(".cm-content");
  await caretToDocEnd(app.page);
  return app;
}

const slash = (app: ComposeApp) => app.page.getByRole("listbox", { name: "Insert" });
const panel = (app: ComposeApp) => app.page.locator(".formula-panel");
const source = (app: ComposeApp) => app.page.getByLabel("Formula in LaTeX");
const chosen = (app: ComposeApp) => slash(app).getByRole("option", { selected: true }).locator(".new-menu__item-label").innerText();

async function pickInsert(app: ComposeApp, name: string): Promise<void> {
  await app.page.getByRole("button", { name: "Insert", exact: true }).click();
  await app.page.getByRole("menuitem", { name: new RegExp(`^${name}`) }).click();
}

describe("the + in the toolbar", () => {
  it("writes a formula from scratch on its own line", async () => {
    const app = await open("Some text.\n\n");
    await pickInsert(app, "Formula");
    await app.page.getByRole("button", { name: "Fraction" }).click();
    await app.page.keyboard.type("1");
    await app.page.keyboard.press("ArrowRight");
    await app.page.keyboard.press("ArrowRight");
    await app.page.keyboard.type("n");
    await panel(app).locator(".insert-panel__preview .katex-display").waitFor();
    await panel(app).getByRole("button", { name: "Insert", exact: true }).click();
    await expect.poll(() => panel(app).isVisible()).toBe(false);
    await editor(app.page).locator(".cm-math-block .katex").waitFor();
    expect(await diskAfterSave(app, "Doc.md")).toBe("Some text.\n\n$$\n\\frac{1}{n}\n$$");
  });

  it("puts a symbol in a sentence, and typing goes on behind it", async () => {
    const app = await open("The angle ");
    await pickInsert(app, "Symbol");
    await app.page.getByRole("button", { name: "theta", exact: true }).click();
    await app.page.keyboard.press("Enter");
    await expect.poll(() => panel(app).isVisible()).toBe(false);
    await app.page.keyboard.type(" is small");
    expect(await diskAfterSave(app, "Doc.md")).toBe("The angle $\\theta$ is small");
  });

  it("has only symbols that can be drawn, and that type LaTeX that can be", async () => {
    const app = await open("");
    await pickInsert(app, "Symbol");
    const groups = app.page.locator(".symbol-palette__group");
    for (let group = 0; group < (await groups.count()); group++) {
      await groups.nth(group).click();
      const symbols = app.page.locator(".symbol-palette__symbol");
      await expect.poll(() => symbols.locator(".katex").count()).toBe(await symbols.count());
      for (let i = 0; i < (await symbols.count()); i++) {
        // A power is typed behind something.
        await source(app).fill("x");
        await symbols.nth(i).click();
        await expect.poll(() => source(app).inputValue()).not.toBe("x");
        await panel(app).locator(".insert-panel__preview .katex").waitFor();
      }
      expect(await panel(app).locator(".katex-error").count()).toBe(0);
    }
  });

  it.each([
    ["Table", "Hello\n\n| Header | Header |\n| --- | --- |\n| Cell | Cell |"],
    ["Divider", "Hello\n\n---"],
    ["Code", "Hello\n\n```\n\n```"],
    ["Diagram", "Hello\n\n```mermaid\nflowchart TD\n  Start --> End\n```"],
  ])("puts a %s under the text, which one undo takes back", async (name, after) => {
    const app = await open("Hello");
    await pickInsert(app, name);
    expect(await diskAfterSave(app, "Doc.md")).toBe(after);
    await app.page.keyboard.press("Meta+z");
    expect(await diskAfterSave(app, "Doc.md")).toBe("Hello");
  });
});

describe("a / on an empty line", () => {
  it("opens the menu, narrows it by what is typed, and Enter puts the block there", async () => {
    const app = await open("Hello\n\n");
    await app.page.keyboard.type("/");
    await slash(app).waitFor();
    await app.page.keyboard.press("ArrowDown");
    await expect.poll(() => chosen(app)).toBe("Symbol");
    await app.page.keyboard.type("di");
    await expect.poll(() => chosen(app)).toBe("Diagram");
    await app.page.keyboard.press("ArrowDown");
    await app.page.keyboard.press("Enter");
    await expect.poll(() => slash(app).isVisible()).toBe(false);
    expect(await diskAfterSave(app, "Doc.md")).toBe("Hello\n\n---");
  });

  it("opens the formula panel, and Escape leaves the note without the word", async () => {
    const app = await open("Hello\n\n");
    await app.page.keyboard.type("/latex");
    await app.page.keyboard.press("Enter");
    await source(app).waitFor();
    await app.page.keyboard.press("Escape");
    await expect.poll(() => panel(app).isVisible()).toBe(false);
    await app.page.keyboard.type("on");
    expect(await diskAfterSave(app, "Doc.md")).toBe("Hello\n\non");
  });

  it.each([
    ["in a sentence", "one", "/two", "one/two"],
    ["in code", "```\n", "/", "```\n/"],
    ["in code behind spaces", "a\n\n    b\n    ", "/", "a\n\n    b\n    /"],
    ["for a word it does not have", "a\n\n", "/usr", "a\n\n/usr"],
  ])("stays text %s", async (_where, note, typed, after) => {
    const app = await open(note);
    await app.page.keyboard.type(typed);
    await expect.poll(() => slash(app).isVisible()).toBe(false);
    expect(await diskAfterSave(app, "Doc.md")).toBe(after);
  });

  it("tells a screen reader which item is chosen", async () => {
    const app = await open("a\n\n");
    await app.page.keyboard.type("/");
    await slash(app).waitFor();
    await app.page.keyboard.press("ArrowDown");
    const said = await editor(app.page).getAttribute("aria-activedescendant");
    await expect.poll(() => app.page.locator(`#${said}`).getAttribute("aria-selected")).toBe("true");
    await app.page.keyboard.press("Escape");
    await expect.poll(() => editor(app.page).getAttribute("aria-activedescendant")).toBeNull();
  });

  it("goes with its line when the note scrolls", async () => {
    const app = await open(`${"line\n\n".repeat(80)}`);
    await app.page.keyboard.press("Meta+ArrowDown");
    await app.page.keyboard.type("/");
    await slash(app).waitFor();
    const top = async () => (await slash(app).boundingBox())!.y;
    const before = await top();
    await app.page.locator(".cm-scroller").evaluate((scroller) => {
      let box: Element | null = scroller;
      while (box && box.scrollHeight <= box.clientHeight + 1) box = box.parentElement;
      box!.scrollTop -= 60;
    });
    await expect.poll(async () => Math.round(Math.abs((await top()) - before))).toBeGreaterThan(30);
  });

  it("stays text after Escape, and Enter is a new line again", async () => {
    const app = await open("a\n\n");
    await app.page.keyboard.type("/");
    await slash(app).waitFor();
    await app.page.keyboard.press("Escape");
    await expect.poll(() => slash(app).isVisible()).toBe(false);
    await app.page.keyboard.press("Enter");
    expect(await slash(app).isVisible()).toBe(false);
    expect((await diskAfterSave(app, "Doc.md")).startsWith("a\n\n/\n")).toBe(true);
  });
});

describe("a formula in the note", () => {
  const NOTE = "Top\n\n$$\nx\n$$\n\nEnd";

  it("opens on a double-click with its LaTeX, and is changed in place", async () => {
    const app = await open(NOTE);
    await app.page.locator(".cm-math-block").dblclick();
    expect(await source(app).inputValue()).toBe("x");
    await source(app).fill("y^2");
    await app.page.keyboard.press("Meta+Enter");
    await expect.poll(() => panel(app).isVisible()).toBe(false);
    expect(await diskAfterSave(app, "Doc.md")).toBe("Top\n\n$$\ny^2\n$$\n\nEnd");
    await app.page.keyboard.press("Meta+z");
    expect(await diskAfterSave(app, "Doc.md")).toBe(NOTE);
  });

  it("is selected by a click, opened by Enter and taken out by Backspace", async () => {
    const app = await open(NOTE);
    await app.page.locator(".cm-math-block").click();
    await app.page.keyboard.press("Enter");
    await source(app).waitFor();
    await app.page.keyboard.press("Escape");
    await app.page.keyboard.press("Backspace");
    expect(await diskAfterSave(app, "Doc.md")).not.toContain("$$");
  });

  it("is refused with a reason where it can not go", async () => {
    const app = await open("a ");
    await pickInsert(app, "Formula");
    await source(app).fill("\\text{\\$5}");
    await app.page.getByText("In the text", { exact: true }).click();
    await panel(app).getByRole("button", { name: "Insert", exact: true }).click();
    await panel(app).getByText(/can’t go there/).waitFor();
    expect(await diskAfterSave(app, "Doc.md")).toBe("a ");
  });
});

describe("from a cell of a table", () => {
  const TABLE = "| a | b |\n| - | - |\n| one | two |";

  async function inCell(): Promise<ComposeApp> {
    const app = await open(`Hello\n\n${TABLE}\n\nEnd`);
    await editor(app.page).getByText("one", { exact: true }).click();
    await app.page.keyboard.press("End");
    return app;
  }

  it("puts a symbol in the cell, and typing goes on there", async () => {
    const app = await inCell();
    await pickInsert(app, "Symbol");
    await app.page.getByRole("button", { name: "pi", exact: true }).click();
    await app.page.keyboard.press("Enter");
    await expect.poll(() => panel(app).isVisible()).toBe(false);
    await app.page.keyboard.type(" more");
    expect(await diskAfterSave(app, "Doc.md")).toBe(`Hello\n\n${TABLE.replace("one", "one$\\pi$ more")}\n\nEnd`);
  });

  it("puts a divider under the table", async () => {
    const app = await inCell();
    await pickInsert(app, "Divider");
    expect(await diskAfterSave(app, "Doc.md")).toBe(`Hello\n\n${TABLE}\n\n---\n\nEnd`);
  });
});

it("closes the panel when another note is opened", async () => {
  const app = await launch({ files: { "A.md": "a\n", "B.md": "b\n" } });
  await app.openFromFinder("A.md");
  await app.page.waitForSelector(".cm-content");
  await pickInsert(app, "Formula");
  await source(app).waitFor();
  await app.row("B.md").click();
  await expect.poll(() => editor(app.page).innerText()).toContain("b");
  expect(await panel(app).isVisible()).toBe(false);
});
