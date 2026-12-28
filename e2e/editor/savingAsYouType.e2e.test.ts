import { describe, expect, it } from "vitest";
import { modal } from "../support/app";
import { caretToDocEnd, editor } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

/** A note saves itself about a second after the last key. */
const SAVED_BY_ITSELF = { timeout: 5000 };

describe("a note's live copy", () => {
  it("takes another program's change next to unsaved typing, and saves both", async () => {
    const app = await launch({ files: { "Doc.md": "# Title\n\nfirst\n\nlast\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToDocEnd(app.page);
    await app.page.keyboard.type("mine");
    await app.write("Doc.md", "# Title changed\n\nfirst\n\nlast\n");
    await app.reportChange("Doc.md");
    await expect.poll(() => editor(app.page).innerText()).toContain("Title changed");
    // The caret is where it was.
    await app.page.keyboard.type(" too");
    await expect.poll(() => app.read("Doc.md"), SAVED_BY_ITSELF).toBe("# Title changed\n\nfirst\n\nlast\nmine too");
  });

  it("goes with the note when it is renamed while one types", async () => {
    const app = await launch({ files: { "Doc.md": "base\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToDocEnd(app.page);
    await app.page.keyboard.type("typed");
    await app.chooseFromRowMenu(app.row("Doc.md"), "Rename…");
    await modal(app.page).locator("#rename-input").fill("Other");
    await modal(app.page).getByRole("button", { name: "Rename", exact: true }).click();
    await expect.poll(() => app.list()).toEqual(["Other.md"]);
    await expect.poll(() => app.read("Other.md"), SAVED_BY_ITSELF).toBe("base\ntyped");
  });

  it("holds plain text as written, and saves what is typed in it", async () => {
    const text = "---\nnot: front matter\n---\r\n**not bold**\n";
    const app = await launch({ files: { "Doc.md": "base\n" } });
    await app.page.waitForSelector(".cm-content");
    await app.write("../list.txt", text);
    await app.openFromFinder("list.txt");
    await app.page.waitForSelector(".plain-text-editor .cm-content");
    await app.page.locator(".plain-text-editor .cm-content").click();
    await app.page.keyboard.press("Meta+ArrowDown");
    await app.page.keyboard.type("more");
    await expect.poll(() => app.read("../list.txt"), SAVED_BY_ITSELF).toBe(`${text}more`);
  });

  it("saves the last words typed before the app quits", async () => {
    const app = await launch({ files: { "Doc.md": "base\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToDocEnd(app.page);
    await app.page.keyboard.type("last words");
    await app.page.evaluate(() =>
      (window as unknown as { __e2e: { emit(event: string, payload: unknown): void } }).__e2e.emit("save-before-quit", null),
    );
    await expect.poll(() => app.calls.some(({ cmd }) => cmd === "quit_saved")).toBe(true);
    expect(await app.read("Doc.md")).toBe("base\nlast words");
  });
});
