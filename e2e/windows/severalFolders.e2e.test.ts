import { describe, expect, it } from "vitest";
import type { ComposeApp } from "../support/app";
import { editor } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

const tree = (app: ComposeApp) => app.page.getByRole("navigation", { name: "Files" });
const named = (app: ComposeApp, name: string) => tree(app).getByRole("button", { name, exact: true });
const switcher = (app: ComposeApp) => app.page.locator(".workspace-switcher__trigger");
const footer = (app: ComposeApp) => app.page.locator(".sidebar-footer__count");

/** "workspace" on Doc.md, with the folder "reading" added beside it through the menu. */
async function twoFolders(reading: Record<string, string> = { "Else.md": "other folder\n", "Sub/Deep.md": "deep\n" }): Promise<ComposeApp> {
  const app = await launch({ files: { "Doc.md": "base\n", "Plan.md": "plan\n" } });
  await app.page.waitForSelector(".cm-content");
  for (const [path, text] of Object.entries(reading)) await app.write(`../reading/${path}`, text);
  app.folderPath = `${app.root}/reading`;
  await switcher(app).click();
  await app.page.getByRole("menuitem", { name: "Add a folder to this window…" }).click();
  await named(app, "reading").waitFor();
  return app;
}

describe("two folders in one window", () => {
  it("shows both, and leaves the user in their note", async () => {
    const app = await twoFolders();
    await expect.poll(() => app.row("Else.md").isVisible()).toBe(true);
    expect(await named(app, "workspace").isVisible()).toBe(true);
    expect(await switcher(app).innerText()).toBe("workspace, reading");
    expect(await footer(app).innerText()).toBe("2 folders · 4 notes");
    expect(await editor(app.page).innerText()).toContain("base");
    await switcher(app).click();
    expect(await app.page.locator(".ws-item--active").count()).toBe(2);
  });

  it("comes back with both, in the note the user was in", async () => {
    const app = await twoFolders();
    await app.row("Else.md").click();
    await expect.poll(() => editor(app.page).innerText()).toContain("other folder");
    await expect.poll(async () => JSON.stringify(app.calls.filter(({ cmd }) => cmd === "workspace_switch"))).toContain("workspaceId");
    await app.page.reload();
    await expect.poll(() => editor(app.page).innerText()).toContain("other folder");
    expect(await switcher(app).innerText()).toBe("workspace, reading");
    expect(await app.row("Doc.md").isVisible()).toBe(true);
  });

  it("folds a folder to its name", async () => {
    const app = await twoFolders();
    await app.row("Else.md").waitFor();
    await named(app, "workspace").click();
    await expect.poll(() => app.row("Doc.md").count()).toBe(0);
    expect(await app.row("Else.md").isVisible()).toBe(true);
    await named(app, "workspace").click();
    await expect.poll(() => app.row("Doc.md").isVisible()).toBe(true);
  });

  it("makes a note in the folder whose + is clicked, and then in the one the user is in", async () => {
    const app = await twoFolders();
    await app.row("Else.md").waitFor();
    await tree(app).getByRole("button", { name: "New note in reading" }).click();
    await expect.poll(() => app.list("../reading")).toEqual(["Else.md", "Sub", "untitled-1.md"]);
    await app.emit("menu://new-note", null);
    await expect.poll(() => app.list("../reading")).toEqual(["Else.md", "Sub", "untitled-1.md", "untitled-2.md"]);
    await app.row("Doc.md").click();
    await expect.poll(() => editor(app.page).innerText()).toContain("base");
    await app.emit("menu://new-note", null);
    await expect.poll(() => app.list()).toEqual(["Doc.md", "Plan.md", "untitled-1.md"]);
  });

  it("acts on a row of the other folder without leaving the note", async () => {
    const app = await twoFolders();
    await app.row("Else.md").waitFor();
    await app.chooseFromRowMenu(app.row("Else.md"), "Duplicate");
    await expect.poll(() => app.list("../reading")).toEqual(["Else copy.md", "Else.md", "Sub"]);
    await expect.poll(() => app.row("Else copy.md").isVisible()).toBe(true);
    expect(await editor(app.page).innerText()).toContain("base");
  });

  it("removes a folder from the window and leaves its files and its place in the list", async () => {
    const app = await twoFolders();
    await app.row("Else.md").click();
    await expect.poll(() => editor(app.page).innerText()).toContain("other folder");
    await app.chooseFromRowMenu(named(app, "reading"), "Remove from this window");
    await expect.poll(() => switcher(app).innerText()).toBe("workspace");
    await expect.poll(() => editor(app.page).innerText()).toContain("base");
    expect(await named(app, "workspace").count()).toBe(0);
    expect(await footer(app).innerText()).toBe("2 notes");
    expect(await app.list("../reading")).toEqual(["Else.md", "Sub"]);
    await switcher(app).click();
    expect(await app.page.getByRole("menuitem", { name: /^reading/ }).count()).toBe(1);
  });

  it("goes to one folder alone when the user opens one not shown", async () => {
    const app = await twoFolders();
    await app.write("../third/New.md", "third folder\n");
    app.folderPath = `${app.root}/third`;
    await switcher(app).click();
    await app.page.getByRole("menuitem", { name: "Open a folder…" }).click();
    await expect.poll(() => switcher(app).innerText()).toBe("third");
    await expect.poll(() => editor(app.page).innerText()).toContain("third folder");
  });

  it("shows an empty folder with something to say", async () => {
    const app = await twoFolders({ "data.csv": "1,2\n" });
    await expect.poll(() => tree(app).innerText()).toContain("No notes yet");
  });

  it("saves what is typed in each, though both have a note of that name", async () => {
    const app = await twoFolders({ "Doc.md": "same name\n" });
    await expect.poll(() => app.row("Doc.md").count()).toBe(2);
    await app.row("Doc.md").nth(1).click();
    await expect.poll(() => editor(app.page).innerText()).toContain("same name");
    await editor(app.page).click();
    await app.page.keyboard.type("X");
    await app.row("Doc.md").nth(0).click();
    await expect.poll(() => editor(app.page).innerText()).toContain("base");
    await editor(app.page).click();
    await app.page.keyboard.type("Y");
    await expect.poll(() => app.read("../reading/Doc.md")).toContain("X");
    await expect.poll(() => app.read("Doc.md")).toContain("Y");
    expect(await app.read("Doc.md")).not.toContain("X");
  });

  it("says on each tab which folder its note is from", async () => {
    const app = await twoFolders({ "Doc.md": "same name\n" });
    await app.row("Doc.md").nth(1).click();
    const tabs = app.page.getByRole("tab", { name: /Doc\.md/ });
    await expect.poll(() => tabs.allInnerTexts()).toEqual(["Doc.md\nworkspace", "Doc.md\nreading"]);
    await tabs.nth(0).click();
    await expect.poll(() => editor(app.page).innerText()).toContain("base");
    await app.page.locator(".editor-tab--active .tab-close").click();
    await expect.poll(() => editor(app.page).innerText()).toContain("same name");
    await app.chooseFromRowMenu(named(app, "workspace"), "Remove from this window");
    await expect.poll(() => tabs.allInnerTexts()).toEqual(["Doc.md"]);
  });

  it("searches both folders at once", async () => {
    const app = await twoFolders({ "Doc.md": "the plan of reading\n" });
    await app.row("Doc.md").nth(1).waitFor();
    await app.page.keyboard.press("Meta+Shift+F");
    const dialog = app.page.getByRole("dialog", { name: "Search workspace" });
    await expect.poll(() => dialog.getByRole("textbox").isEnabled()).toBe(true);
    await dialog.getByRole("textbox").fill("plan");
    await expect.poll(async () => (await dialog.locator(".search-popover__result-path").allInnerTexts()).sort()).toEqual(["reading › Doc.md", "workspace › Plan.md"]);
    await dialog.getByRole("button", { name: /reading › Doc\.md/ }).click();
    await expect.poll(() => editor(app.page).innerText()).toContain("the plan of reading");
  });
});
