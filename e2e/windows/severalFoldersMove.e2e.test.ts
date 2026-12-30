import { existsSync } from "node:fs";
import { describe, expect, it } from "vitest";
import type { ComposeApp } from "../support/app";
import { editor } from "../support/editor";
import { useCompose } from "../support/session";
import { named, twoFolders } from "../support/twoFolders";

const launch = useCompose();

const READING = { "Else.md": "other folder\n", "Sub/Deep.md": "deep\n" };
const shownText = (app: ComposeApp) => editor(app.page).innerText();
const inReading = (app: ComposeApp, path: string) => `${app.root}/reading/${path}`;

describe("dragging from one folder of the window to the other", () => {
  it("takes a note there, with its tab and what was just typed", async () => {
    const app = await twoFolders(launch, READING);
    await app.row("Doc.md").click();
    await expect.poll(() => shownText(app)).toContain("base");
    await editor(app.page).click();
    await app.page.keyboard.press("Meta+ArrowDown");
    await app.page.keyboard.type(" typed");
    await app.row("Doc.md").dragTo(app.row("Sub"));

    await expect.poll(() => existsSync(inReading(app, "Sub/Doc.md"))).toBe(true);
    expect(existsSync(`${app.workspaceDir}/Doc.md`)).toBe(false);
    await app.page.locator('.file-row-wrapper [title="Sub/Doc.md"]').first().waitFor();
    await expect.poll(() => shownText(app)).toContain("typed");
    await editor(app.page).click();
    await app.page.keyboard.press("Meta+ArrowDown");
    await app.page.keyboard.type(" after");
    await expect.poll(() => app.read("../reading/Sub/Doc.md"), { timeout: 5_000 }).toMatch(/base\s+typed after/);
    expect(existsSync(`${app.workspaceDir}/Doc.md`)).toBe(false);
  });

  it("takes a folder there, by the other folder's name", async () => {
    const app = await twoFolders(launch, READING);
    await app.row("Sub").dragTo(named(app, "workspace"));
    await expect.poll(() => existsSync(`${app.workspaceDir}/Sub/Deep.md`)).toBe(true);
    await expect.poll(() => app.row("Sub").count()).toBe(1);
    expect(existsSync(inReading(app, "Sub"))).toBe(false);
  });

  it("takes the versions along", async () => {
    const app = await twoFolders(launch, READING);
    const { workspaces } = (await app.bridge.mustCall("workspace_list", {})) as { workspaces: { id: string; path: string }[] };
    const reading = workspaces.find(({ path }) => path.endsWith("/reading"))!.id;
    await app.row("Doc.md").dragTo(app.row("Else.md"));
    await expect.poll(() => existsSync(inReading(app, "Doc.md"))).toBe(true);
    const kept = (workspaceId: string) => app.bridge.mustCall<unknown[]>("workspace_list_versions", { workspaceId, relativePath: "Doc.md" });
    await expect.poll(async () => (await kept(reading)).length).toBeGreaterThan(0);
    expect(await kept(app.workspaceId)).toEqual([]);
  });

  it("replaces nothing, and says so", async () => {
    const app = await twoFolders(launch, { "Doc.md": "theirs\n", "Zed.md": "z\n" });
    await app.row("Plan.md").waitFor();
    await app.row("Doc.md").first().dragTo(app.row("Zed.md"));
    await expect.poll(() => app.page.getByText("Doc.md already exists").count()).toBeGreaterThan(0);
    expect([await app.read("Doc.md"), await app.read("../reading/Doc.md")]).toEqual(["base\n", "theirs\n"]);
  });

  it("leaves the user in the note they are editing", async () => {
    const app = await twoFolders(launch, READING);
    await app.row("Doc.md").click();
    await expect.poll(() => shownText(app)).toContain("base");
    await app.row("Else.md").click();
    await expect.poll(() => shownText(app)).toContain("other folder");
    await app.row("Doc.md").dragTo(app.row("Sub"));
    await expect.poll(() => existsSync(inReading(app, "Sub/Doc.md"))).toBe(true);
    await expect.poll(() => app.row("Doc.md").count()).toBe(0);
    expect(await shownText(app)).toContain("other folder");
  });

  it("closes its tab in a window that does not show the other folder", async () => {
    const app = await twoFolders(launch, READING);
    const other = await app.newWindow();
    await other.getByRole("button", { name: /workspace/ }).first().click();
    await other.locator('[title="Doc.md"]').first().click();
    await expect.poll(() => other.locator(".cm-content").innerText()).toContain("base");
    await app.row("Doc.md").dragTo(app.row("Else.md"));
    await expect.poll(() => existsSync(inReading(app, "Doc.md"))).toBe(true);
    await expect.poll(() => other.locator('[title="Doc.md"]').count()).toBe(0);
    expect(existsSync(`${app.workspaceDir}/Doc.md`)).toBe(false);
  });
});
