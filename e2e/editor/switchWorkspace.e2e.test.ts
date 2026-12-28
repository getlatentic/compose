import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, it } from "vitest";
import { caretToDocEnd, editor } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

it("typing just before switching workspace is saved in the note it was typed in", async () => {
  const app = await launch({ files: { "Here.md": "here\n" } });
  await app.page.waitForSelector(".cm-content");
  const other = join(app.root, "Elsewhere");
  await mkdir(other);
  await writeFile(join(other, "There.md"), "there\n");
  await app.bridge.mustCall("workspace_add", { path: other });
  await app.bridge.mustCall("workspace_switch", { workspaceId: app.workspaceId });
  await app.page.reload();
  await app.page.waitForSelector(".cm-content");

  await caretToDocEnd(app.page);
  await app.page.getByRole("button", { name: "workspace", exact: true }).click();
  const choice = app.page.getByRole("menuitem", { name: /Elsewhere/ });
  await choice.waitFor();
  // Typed with the menu's choice one press away, so the editor still holds it.
  await editor(app.page).evaluate((element) => {
    (element as HTMLElement).focus();
    document.execCommand("insertText", false, "typed");
  });
  await choice.evaluate((element) => (element as HTMLElement).click());

  await expect.poll(() => editor(app.page).innerText()).toContain("there");
  await expect.poll(() => app.read("Here.md")).toBe("here\ntyped");
  expect(await readFile(join(other, "There.md"), "utf8")).toBe("there\n");
});
