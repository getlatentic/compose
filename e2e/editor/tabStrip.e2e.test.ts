import { writeFile } from "node:fs/promises";
import path from "node:path";
import { describe, expect, it } from "vitest";

import type { ComposeApp } from "../support/app";
import { useCompose } from "../support/session";

const names = Array.from({ length: 12 }, (_, index) => `A note with a long name ${String(index + 1).padStart(2, "0")}.md`);
const files = Object.fromEntries(names.map((name) => [name, `# ${name}\n`]));

/** Whether the whole tab of the note in hand is in the strip as the user sees it. */
const isActiveTabShown = (app: ComposeApp) =>
  app.page.locator(".tab-strip__scroll").evaluate((strip) => {
    const tab = strip.querySelector(".editor-tab--active")?.getBoundingClientRect();
    const { left, right } = strip.getBoundingClientRect();
    return tab !== undefined && tab.left >= left - 1 && tab.right <= right + 1;
  });

const launch = useCompose();

describe("the tab strip", () => {
  it("shows the tab of each note that opens, and of one gone back to", async () => {
    const app = await launch({ files });
    // Its tab comes after those of the folder's notes, so they open in between.
    for (const name of ["Outside with a long name 1.md", "Outside with a long name 2.md", "Outside with a long name 3.md"]) {
      await writeFile(path.join(app.root, name), "outside\n");
      await app.openFromFinder(name);
      await expect.poll(() => isActiveTabShown(app), { message: name }).toBe(true);
    }
    for (const name of [...names, names[0], names[11], names[5]]) {
      await app.row(name).click();
      await expect.poll(() => app.page.locator(".editor-tab--active").innerText()).toContain(name);
      await expect.poll(() => isActiveTabShown(app), { message: name }).toBe(true);
    }
  });
});
