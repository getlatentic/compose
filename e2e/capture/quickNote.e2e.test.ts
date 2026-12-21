import { describe, expect, it } from "vitest";
import { useCompose } from "../support/session";

const launch = useCompose();

describe("quick note window", () => {
  it("saves what was typed as a note in the workspace and clears the draft", async () => {
    const app = await launch({ files: { "Existing.md": "x\n" }, entry: "capture.html" });
    await app.page.getByRole("region", { name: "Quick note" }).locator(".cm-content").click();
    await app.page.keyboard.type("Groceries");
    await app.page.keyboard.press("Enter");
    await app.page.keyboard.type("milk and eggs");
    await app.page.getByRole("button", { name: /Save/ }).click();

    await expect.poll(() => app.list()).toContain("Groceries.md");
    expect(await app.read("Groceries.md")).toContain("milk and eggs");
    expect(await app.read("Existing.md")).toBe("x\n");
    const drafts = await app.bridge.mustCall<unknown[]>("quick_notes");
    expect(drafts).toEqual([]);
  });

  it("will not save a blank note", async () => {
    const app = await launch({ files: { "Existing.md": "x\n" }, entry: "capture.html" });
    await app.page.getByRole("region", { name: "Quick note" }).locator(".cm-content").click();
    expect(await app.page.getByRole("button", { name: /Save/ }).isDisabled()).toBe(true);
    await app.page.keyboard.type("now it has text");
    await expect.poll(() => app.page.getByRole("button", { name: /Save/ }).isDisabled()).toBe(false);
    expect(await app.list()).toEqual(["Existing.md"]);
  });
});
