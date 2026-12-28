import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { modal, type ComposeApp } from "../support/app";
import { caretToLineEnd, diskAfterSave } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

const latin1 = (text: string) => new Uint8Array(Buffer.from(text, "latin1"));
const CAFE = latin1("# Menu\n\nLe café préféré\n");

const shownText = (app: ComposeApp) => app.page.getByLabel("Converted text");
const convertButton = (app: ComposeApp) => app.page.getByRole("button", { name: "Convert to UTF-8" });
const bytes = async (app: ComposeApp, name: string) => new Uint8Array(await readFile(join(app.workspaceDir, name)));

/** The first note opens by itself. One changed on disk while it is shown must
 *  not be that one: this click would read it again, before or after the change. */
async function open(app: ComposeApp, name: string) {
  await app.row(name).click();
}

describe("a note that is not UTF-8", () => {
  it("opens converted and read-only, and typing leaves the file as it was", async () => {
    const app = await launch({ files: { "Menu.md": CAFE } });
    await open(app, "Menu.md");
    await expect.poll(() => shownText(app).innerText()).toContain("Le café préféré");

    await shownText(app).click();
    await app.page.keyboard.type("lost words");
    await app.page.waitForTimeout(2000);
    expect(await shownText(app).innerText()).not.toContain("lost words");
    expect(await bytes(app, "Menu.md")).toEqual(CAFE);
  });

  it("can be read as another encoding, still without a change to the file", async () => {
    const app = await launch({ files: { "Menu.md": CAFE } });
    await open(app, "Menu.md");
    const readAs = app.page.getByLabel("Read as");
    await expect.poll(() => readAs.inputValue()).toBe("windows-1252");
    await readAs.selectOption("windows-1251");
    await expect.poll(() => shownText(app).innerText()).toContain("Le cafй prйfйrй");
    expect(await bytes(app, "Menu.md")).toEqual(CAFE);
  });

  it("keeps showing the text when the chosen encoding cannot read the file", async () => {
    const utf16 = new Uint8Array([0xff, 0xfe, ...Buffer.from("Le café\n", "utf16le")]);
    const app = await launch({ files: { "Menu.md": utf16 } });
    await open(app, "Menu.md");
    const readAs = app.page.getByLabel("Read as");
    await expect.poll(() => readAs.inputValue()).toBe("UTF-16LE");
    await readAs.selectOption("windows-1252");
    await expect.poll(() => app.page.getByText("cannot be read as windows-1252").count()).toBe(1);
    expect(await shownText(app).innerText()).toContain("Le café");
    expect(await readAs.inputValue()).toBe("UTF-16LE");
  });

  it("is found by search, by its own letters", async () => {
    const app = await launch({ files: { "Alpha.md": "# Alpha\n", "Menu.md": CAFE } });
    await app.page.getByRole("button", { name: "Search notes" }).click();
    await app.page.getByRole("textbox", { name: "Search workspace" }).fill("café préféré");
    await app.page.getByRole("dialog", { name: "Search workspace" }).getByRole("button", { name: /Menu\.md/ }).click();
    await expect.poll(() => shownText(app).innerText()).toContain("Le café préféré");
    expect(await bytes(app, "Menu.md")).toEqual(CAFE);
  });

  it("becomes an ordinary note once converted", async () => {
    const app = await launch({ files: { "Menu.md": CAFE } });
    await open(app, "Menu.md");
    await convertButton(app).click();
    await expect.poll(() => shownText(app).count()).toBe(0);
    expect(await app.read("Menu.md")).toBe("# Menu\n\nLe café préféré\n");

    await caretToLineEnd(app.page, 3);
    await app.page.keyboard.type(" à midi");
    expect(await diskAfterSave(app, "Menu.md")).toBe("# Menu\n\nLe café préféré à midi\n");
  });

  it("is not converted over a change made in another app, which is shown instead", async () => {
    const app = await launch({ files: { "Alpha.md": "# Alpha\n", "Menu.md": CAFE } });
    await open(app, "Menu.md");
    await convertButton(app).waitFor();
    const theirs = latin1("Le thé préféré\n");
    await app.write("Menu.md", theirs);
    await convertButton(app).click();
    await expect.poll(() => shownText(app).innerText()).toContain("Le thé préféré");
    expect(await bytes(app, "Menu.md")).toEqual(theirs);
  });

  it("is read afresh after a change made in another app, whatever its encoding is now", async () => {
    const app = await launch({ files: { "Alpha.md": "# Alpha\n", "Menu.md": CAFE } });
    await open(app, "Menu.md");
    await convertButton(app).waitFor();
    await app.write("Menu.md", new Uint8Array([0xff, 0xfe, ...Buffer.from("Le thé\n", "utf16le")]));
    await convertButton(app).click();
    await expect.poll(() => shownText(app).innerText()).toContain("Le thé");
    expect(await app.page.getByLabel("Read as").inputValue()).toBe("UTF-16LE");
    await convertButton(app).click();
    await expect.poll(() => app.read("Menu.md")).toBe("Le thé\n");
  });

  it("opens by itself once another app saves it as UTF-8", async () => {
    const app = await launch({ files: { "Alpha.md": "# Alpha\n", "Menu.md": CAFE } });
    await open(app, "Menu.md");
    await convertButton(app).waitFor();
    await app.write("Menu.md", "Le thé, corrigé\n");
    await app.reportChange("Menu.md");
    await expect.poll(() => app.page.locator(".cm-content[contenteditable=true]").innerText()).toContain("Le thé, corrigé");
    expect(await convertButton(app).count()).toBe(0);
  });

  it("asks before converting when some characters would be lost", async () => {
    const damaged = new Uint8Array([...Buffer.from("Ọjọ́ dára púpọ̀ "), 0xe1, 0x0a]);
    const app = await launch({ files: { "Damaged.md": damaged } });
    await open(app, "Damaged.md");
    await expect.poll(() => shownText(app).innerText()).toContain("Ọjọ́ dára púpọ̀ �");

    await convertButton(app).click();
    await modal(app.page).getByRole("button", { name: "Cancel" }).click();
    expect(await bytes(app, "Damaged.md")).toEqual(damaged);

    await convertButton(app).click();
    await modal(app.page).getByRole("button", { name: "Convert anyway" }).click();
    await expect.poll(() => app.read("Damaged.md")).toBe("Ọjọ́ dára púpọ̀ �\n");
    await expect.poll(() => shownText(app).count()).toBe(0);
  });
});

it("a file that is not text says so and offers no conversion", async () => {
  const app = await launch({ files: { "Image.md": new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0, 0]) } });
  await open(app, "Image.md");
  await expect.poll(() => app.page.getByRole("heading", { name: "This file isn't text" }).count()).toBe(1);
  expect(await convertButton(app).count()).toBe(0);
});

it("a note that is too long or not UTF-8 is restored at launch without an error", async () => {
  for (const files of [{ "Menu.md": CAFE }, { "Big.md": "A line of a long note.\n".repeat(100_000) }]) {
    const app = await launch({ files });
    await app.page.locator(".cm-content").first().waitFor();
    await app.page.waitForTimeout(1000);
    expect(await app.page.getByText("Could not restore open file").count(), Object.keys(files)[0]).toBe(0);
  }
});
