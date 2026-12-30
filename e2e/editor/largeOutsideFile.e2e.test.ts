import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, it } from "vitest";

import { useCompose } from "../support/session";

const launch = useCompose();

const LARGE = `# Large\n\n${"A line of a long file.\n\n".repeat(100_000)}`;

it("a large file outside every folder opens, saves, and shows what another program wrote", async () => {
  const app = await launch({ files: { "Doc.md": "base\n" } });
  await app.page.waitForSelector(".cm-content");
  const file = join(app.root, "Outside.md");
  await writeFile(file, LARGE);
  await app.openFromFinder("Outside.md");

  const title = app.page.locator(".large-document .cm-line").first();
  await expect.poll(() => title.innerText(), { timeout: 10_000 }).toContain("Large");
  await title.click();
  await app.page.keyboard.press("End");
  await app.page.keyboard.type(" typed");
  const saved = LARGE.replace("# Large", "# Large typed");
  await expect.poll(async () => (await readFile(file, "utf8")) === saved, { timeout: 15_000 }).toBe(true);

  await writeFile(file, LARGE.replace("# Large", "# Written elsewhere"));
  await app.page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect.poll(() => title.innerText(), { timeout: 10_000 }).toContain("Written elsewhere");
});
