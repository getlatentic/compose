import { describe, expect, it } from "vitest";
import { useCompose } from "../support/session";

const launch = useCompose();

async function openEditorSettings(app: Awaited<ReturnType<typeof launch>>) {
  await app.page.waitForSelector(".cm-content");
  await app.page.getByRole("button", { name: "Open settings" }).click();
  await app.page.getByRole("button", { name: "Editor", exact: true }).click();
}

describe("theme picker", () => {
  it("chooses another theme, restyles the note, and keeps it after a reload", async () => {
    const app = await launch({ files: { "Doc.md": "base\n" } });
    await openEditorSettings(app);
    const trigger = app.page.getByRole("button", { name: /^Theme: / });
    expect(await trigger.innerText()).toContain("Classic");
    const before = await app.page.evaluate(() => document.documentElement.getAttribute("data-palette"));

    await trigger.click();
    const options = app.page.getByRole("listbox", { name: "Theme" }).getByRole("option");
    expect(await options.count()).toBeGreaterThan(1);
    const other = options.filter({ hasNotText: "Classic" }).first();
    const name = (await other.innerText()).trim();
    await other.click();

    await expect.poll(() => app.page.getByRole("button", { name: /^Theme: / }).innerText()).toContain(name);
    await expect
      .poll(() => app.page.evaluate(() => document.documentElement.getAttribute("data-palette")))
      .not.toBe(before);

    await app.page.reload();
    await app.page.getByRole("button", { name: "Open settings" }).click();
    await app.page.getByRole("button", { name: "Editor", exact: true }).click();
    expect(await app.page.getByRole("button", { name: /^Theme: / }).innerText()).toContain(name);
  });

  it("takes the arrow keys and Return once its button is clicked", async () => {
    const app = await launch({ files: { "Doc.md": "base\n" } });
    await openEditorSettings(app);
    const trigger = app.page.getByRole("button", { name: /^Theme: / });

    await trigger.click();
    await app.page.keyboard.press("ArrowDown");
    await app.page.keyboard.press("Enter");

    await expect.poll(() => trigger.innerText()).not.toContain("Classic");
    expect(await app.page.getByRole("listbox", { name: "Theme" }).count()).toBe(0);
  });
});
