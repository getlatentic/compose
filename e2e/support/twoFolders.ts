import type { ComposeApp, LaunchOptions } from "./app";

/** A window that shows two folders, and where things are in it. */

export const tree = (app: ComposeApp) => app.page.getByRole("navigation", { name: "Files" });
export const named = (app: ComposeApp, name: string) => tree(app).getByRole("button", { name, exact: true });
export const switcher = (app: ComposeApp) => app.page.locator(".workspace-switcher__trigger");
export const footer = (app: ComposeApp) => app.page.locator(".sidebar-footer__count");

/** "workspace" on Doc.md, with the folder "reading" added beside it through the menu. */
export async function twoFolders(
  launch: (options: LaunchOptions) => Promise<ComposeApp>,
  reading: Record<string, string> = { "Else.md": "other folder\n", "Sub/Deep.md": "deep\n" },
  options: LaunchOptions = {},
): Promise<ComposeApp> {
  const app = await launch({ ...options, files: { "Doc.md": "base\n", "Plan.md": "plan\n" } });
  await app.page.waitForSelector(".cm-content");
  for (const [path, text] of Object.entries(reading)) await app.write(`../reading/${path}`, text);
  app.folderPath = `${app.root}/reading`;
  await switcher(app).click();
  await app.page.getByRole("menuitem", { name: "Add a folder to this window…" }).click();
  await named(app, "reading").waitFor();
  return app;
}
