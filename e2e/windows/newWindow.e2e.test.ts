import type { Page } from "playwright";
import { describe, expect, it } from "vitest";
import { modal, type ComposeApp } from "../support/app";
import { editor } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

/** The app on `workspace`, with a second folder in its list, and a new window. */
async function newWindow(): Promise<{ app: ComposeApp; asking: Page }> {
  const app = await launch({ files: { "Doc.md": "base\n" } });
  await app.page.waitForSelector(".cm-content");
  await app.write("../second/Else.md", "other folder\n");
  await app.bridge.mustCall("workspace_add", { path: `${app.root}/second` });
  await app.bridge.mustCall("workspace_switch", { workspaceId: app.workspaceId });
  await app.page.reload();
  await app.page.waitForSelector(".cm-content");
  const asking = await app.newWindow();
  await heading(asking).waitFor();
  return { app, asking };
}

const heading = (page: Page) => page.getByRole("heading", { name: "Choose a folder" });
const folder = (page: Page, name: string) => page.getByRole("button", { name: new RegExp(`^${name}`) });

describe("a new window", () => {
  it("asks for a folder, and says which one another window shows", async () => {
    const { app, asking } = await newWindow();
    await expect.poll(() => folder(asking, "workspace").innerText()).toContain("Open in another window");
    expect(await folder(asking, "second").innerText()).not.toContain("Open in another window");
    expect(await asking.getByRole("navigation", { name: "Files" }).count()).toBe(0);
    expect(await editor(asking).count()).toBe(0);

    await folder(asking, "second").click();
    await expect.poll(() => editor(asking).innerText()).toContain("other folder");
    expect(await editor(app.page).innerText()).toContain("base");
    await asking.reload();
    await expect.poll(() => editor(asking).innerText()).toContain("other folder");
  });

  it("shows a folder that another window shows too", async () => {
    const { app, asking } = await newWindow();
    await folder(asking, "workspace").click();
    await expect.poll(() => editor(asking).innerText()).toContain("base");
    expect(await editor(app.page).innerText()).toContain("base");
  });

  it("shows a folder that is not in the list yet", async () => {
    const { app, asking } = await newWindow();
    await app.write("../third/New.md", "from the dialog\n");
    app.folderPath = `${app.root}/third`;
    await asking.getByRole("button", { name: "Open another folder…" }).click();
    await expect.poll(() => editor(asking).innerText()).toContain("from the dialog");
    expect(await editor(app.page).innerText()).toContain("base");
  });

  it("goes on asking when another window changes the list", async () => {
    const { app, asking } = await newWindow();
    await app.page.locator(".workspace-switcher__trigger").click();
    await app.page.getByRole("menuitem", { name: /^second/ }).click();
    await expect.poll(() => folder(asking, "second").innerText()).toContain("Open in another window");
    expect(await heading(asking).count()).toBe(1);
    expect(await folder(asking, "workspace").innerText()).not.toContain("Open in another window");
  });

  it("offers nothing that needs a folder", async () => {
    const { app, asking } = await newWindow();
    await app.emit("menu://new-folder", null, asking);
    await app.emit("menu://new-note", null, asking);
    await asking.keyboard.press("Meta+Shift+F");
    await folder(asking, "second").click();
    await expect.poll(() => editor(asking).innerText()).toContain("other folder");
    expect(await modal(asking).count()).toBe(0);
    expect(await asking.locator(".search-popover").count()).toBe(0);
    await app.emit("menu://new-folder", null, asking);
    await expect.poll(() => modal(asking).count()).toBe(1);
  });

  it("keeps text sent from another app until its folder is chosen", async () => {
    const { app, asking } = await newWindow();
    await app.noteFromAnotherApp("kept for later", asking);
    await asking.waitForTimeout(300);
    await folder(asking, "second").click();
    await expect.poll(() => editor(asking).innerText()).toContain("kept for later");
    expect(await app.list("../second")).toHaveLength(2);
    expect(await app.list()).toEqual(["Doc.md"]);
  });
});
