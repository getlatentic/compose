import { writeFile } from "node:fs/promises";
import path from "node:path";
import { describe, expect, it } from "vitest";
import type { ComposeApp } from "../support/app";
import { useCompose } from "../support/session";

const launch = useCompose();

const names = (count: number) => Array.from({ length: count }, (_, index) => `Outside ${index + 1}.md`);

/** The app with this many files open from outside every folder, the last one shown. */
async function openedFromOutside(count: number): Promise<ComposeApp> {
  const app = await launch({ files: { "Doc.md": "base\n" } });
  await app.page.waitForSelector(".cm-content");
  for (const name of names(count)) {
    await writeFile(path.join(app.root, name), `# ${name}\n`);
    await app.openFromFinder(name);
    await row(app, name).waitFor();
  }
  return app;
}

const section = (app: ComposeApp) => app.page.getByRole("region", { name: "External files" });
const list = (app: ComposeApp) => section(app).getByRole("list");
const row = (app: ComposeApp, name: string) => section(app).getByRole("listitem").filter({ hasText: name });

describe("files from outside every folder, in the sidebar", () => {
  it("take only as much room as a few files need", async () => {
    const app = await openedFromOutside(2);
    await expect.poll(() => row(app, "Outside 2.md").count()).toBe(1);
    expect(await list(app).evaluate((box) => box.scrollHeight - box.clientHeight)).toBe(0);
  });

  it("scroll in a short box when there are many, with half a row showing there are more", async () => {
    const app = await openedFromOutside(12);
    await expect.poll(() => row(app, "Outside 12.md").count()).toBe(1);
    const { shown, rowHeight } = await list(app).evaluate((box) => {
      const [first, second] = Array.from(box.children).map((child) => child.getBoundingClientRect().top);
      return { shown: box.clientHeight, rowHeight: second - first };
    });
    expect(shown / rowHeight).toBeCloseTo(4.5, 1);
  });

  it("bring the open one into view", async () => {
    const app = await openedFromOutside(12);
    const isInView = (name: string) =>
      row(app, name).evaluate((element) => {
        const [own, box] = [element, element.parentElement!].map((each) => each.getBoundingClientRect());
        return own.top >= box.top - 1 && own.bottom <= box.bottom + 1;
      });
    await expect.poll(() => isInView("Outside 12.md")).toBe(true);
    await app.page.getByRole("tab", { name: /^Outside 1\.md/ }).click();
    await expect.poll(() => isInView("Outside 1.md")).toBe(true);
  });
});
