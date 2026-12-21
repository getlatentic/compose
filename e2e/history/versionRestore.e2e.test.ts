import { describe, expect, it } from "vitest";
import { caretToDocEnd, diskAfterSave } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

describe("version history", () => {
  it("restores an earlier saved version to disk and to the editor, and keeps the one it replaced", async () => {
    const app = await launch({ files: { "Doc.md": "base\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToDocEnd(app.page);
    await app.page.keyboard.type("version one");
    expect(await diskAfterSave(app, "Doc.md")).toBe("base\nversion one");
    await app.page.keyboard.type(" and two");
    expect(await diskAfterSave(app, "Doc.md")).toBe("base\nversion one and two");

    await app.page.getByRole("button", { name: "Previous versions" }).click();
    const dialog = app.page.getByRole("dialog", { name: "Doc.md" });
    await expect.poll(() => dialog.getByRole("button", { name: "Restore" }).count()).toBe(2);
    expect(await dialog.getByRole("button", { name: "Restore" }).first().isDisabled()).toBe(true);
    await dialog.getByRole("button", { name: "Restore" }).last().click();

    await expect.poll(() => app.read("Doc.md")).toBe("base\nversion one");
    await expect.poll(() => app.page.locator(".cm-content").first().innerText()).toContain("version one");
    expect(await app.page.locator(".cm-content").first().innerText()).not.toContain("and two");

    // The restore is itself undoable: the replaced text is a version again.
    const versions = await app.bridge.mustCall<{ revisionId: string }[]>("workspace_list_versions", {
      workspaceId: app.workspaceId,
      relativePath: "Doc.md",
    });
    expect(versions.length).toBeGreaterThanOrEqual(2);
  });
});
