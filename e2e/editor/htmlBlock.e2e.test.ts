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

const panel = (app: ComposeApp) => app.page.locator(".html-panel");
const source = (app: ComposeApp) => panel(app).getByLabel("HTML", { exact: true }).and(app.page.locator("textarea"));
const drawn = (app: ComposeApp) => editor(app.page).locator(".cm-html-block");

const DETAILS = "<details>\n<summary>How we chose</summary>\nEvery tenth reply.\n</details>";

describe("a block of HTML", () => {
  it("is written from scratch with a preview, and opens with a click", async () => {
    const app = await open("Method\n\n");
    await app.page.getByRole("button", { name: "Insert", exact: true }).click();
    await app.page.getByRole("menuitem", { name: /^HTML/ }).click();
    await source(app).fill("<details>\n<summary>How we chose</summary>");
    await expect.poll(() => panel(app).getByRole("status").last().innerText()).toBe("One of the tags isn’t closed yet.");
    expect(await panel(app).getByRole("button", { name: "Insert", exact: true }).isDisabled()).toBe(true);
    await source(app).fill(DETAILS);
    await panel(app).locator(".html-preview summary").waitFor();
    await app.page.keyboard.press("Meta+Enter");
    await expect.poll(() => panel(app).isVisible()).toBe(false);
    const before = (await drawn(app).boundingBox())!.height;
    await drawn(app).locator("summary").click();
    await expect.poll(async () => (await drawn(app).boundingBox())!.height).toBeGreaterThan(before);
    expect(await diskAfterSave(app, "Doc.md")).toBe(`Method\n\n${DETAILS}`);
  });

  it("goes in from the / menu, and typing goes on under it", async () => {
    const app = await open("");
    await app.page.keyboard.type("/html");
    await app.page.keyboard.press("Enter");
    await source(app).fill("<p>one</p>\n\n<p>two</p>");
    await app.page.keyboard.press("Meta+Enter");
    await drawn(app).waitFor();
    await app.page.keyboard.type("Under it");
    expect(await diskAfterSave(app, "Doc.md")).toBe("<p>one</p>\n<p>two</p>\n\nUnder it");
  });

  it("opens on a double-click and is changed in place", async () => {
    const app = await open("a\n\n<p>one\ntwo</p>\n\nb");
    await drawn(app).locator("p").dblclick();
    await expect.poll(() => source(app).inputValue()).toBe("<p>one\ntwo</p>");
    await source(app).fill("<p>three</p>");
    await panel(app).getByRole("button", { name: "Update" }).click();
    await expect.poll(() => drawn(app).innerText()).toContain("three");
    expect(await diskAfterSave(app, "Doc.md")).toBe("a\n\n<p>three</p>\n\nb");
  });

  it("opens with its Edit button, and Escape changes nothing", async () => {
    const app = await open("a\n\n<p>one\ntwo</p>");
    await drawn(app).hover();
    await drawn(app).locator(".cm-html-edit").click();
    await source(app).fill("<p>three</p>");
    await app.page.keyboard.press("Escape");
    await expect.poll(() => panel(app).isVisible()).toBe(false);
    expect(await app.read("Doc.md")).toBe("a\n\n<p>one\ntwo</p>");
  });

  it("runs no script, and a link in it does not take the app away", async () => {
    const app = await open('a\n\n<div>\n<script>document.title = "taken"</script>\n<img src="x" onerror="document.title = \'taken\'">\n<a href="missing.html">link</a>\n</div>\n\nb');
    const address = app.page.url();
    await drawn(app).locator("a").click();
    await app.page.waitForTimeout(300);
    expect(app.page.url()).toBe(address);
    expect(await app.page.title()).not.toBe("taken");
  });

  it("is taken out whole by a click and Backspace, and comes back with undo", async () => {
    const app = await open("a\n\n<p>one\ntwo</p>\n\nb");
    await drawn(app).locator("p").click();
    await app.page.keyboard.press("Backspace");
    await expect.poll(() => drawn(app).count()).toBe(0);
    await app.page.keyboard.press("Meta+z");
    await drawn(app).waitFor();
  });

  it("does not undo what was changed in the note while its panel was open", async () => {
    const app = await open("a\n\n<p>one\ntwo</p>\n\nb");
    await drawn(app).locator("p").dblclick();
    await source(app).fill("<p>mine</p>");
    await app.write("Doc.md", "a\n\n<p>one\ntheirs</p>\n\nb");
    await app.reportChange("Doc.md");
    await expect.poll(() => drawn(app).innerText()).toContain("theirs");
    await panel(app).getByRole("button", { name: "Update" }).click();
    await expect.poll(() => panel(app).getByRole("status").last().innerText()).toContain("The note changed here");
    expect(await app.read("Doc.md")).toContain("theirs");
  });

  it("closes its panel when another note is shown", async () => {
    const app = await launch({ files: { "Doc.md": "a\n\n<p>one\ntwo</p>", "Other.md": "other" } });
    await app.row("Doc.md").click();
    await drawn(app).locator("p").dblclick();
    await panel(app).waitFor();
    await app.row("Other.md").click();
    await expect.poll(() => panel(app).isVisible()).toBe(false);
  });
});
