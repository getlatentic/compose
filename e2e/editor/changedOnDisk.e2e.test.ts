import { describe, expect, it } from "vitest";
import type { ComposeApp } from "../support/app";
import { caretToDocEnd, diskAfterSave, editor } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

/** Longer than the note waits before it saves itself. */
const PAST_AUTOSAVE_MS = 2500;

const question = (app: ComposeApp) => app.page.getByText("Doc.md was changed on disk since you opened it.");

/** `Doc.md` with typing not yet saved when another program saves it too. */
async function typedWhileChanged(savedFirst = ""): Promise<ComposeApp> {
  const app = await launch({ files: { "Doc.md": "base\n" } });
  await app.page.waitForSelector(".cm-content");
  await caretToDocEnd(app.page);
  if (savedFirst) {
    await app.page.keyboard.type(savedFirst);
    expect(await diskAfterSave(app, "Doc.md")).toBe(`base\n${savedFirst}`);
  }
  await app.page.keyboard.type("mine");
  await app.write("Doc.md", "theirs\n");
  await app.reportChange("Doc.md");
  await question(app).waitFor();
  return app;
}

/** Restore the `nth` version from the newest, 0 being the file as it is. */
async function restore(app: ComposeApp, nth: number): Promise<void> {
  await app.page.getByRole("button", { name: "Previous versions" }).click();
  const dialog = app.page.getByRole("dialog", { name: "Doc.md" });
  await dialog.getByRole("button", { name: "Restore" }).nth(nth).click();
  await expect.poll(() => dialog.isVisible()).toBe(false);
}

describe("a note changed on disk while it has unsaved typing", () => {
  it("keeps both until the user chooses, and then writes theirs", async () => {
    const app = await typedWhileChanged();
    await app.page.keyboard.type(" too");
    await app.page.waitForTimeout(PAST_AUTOSAVE_MS);
    expect(await app.read("Doc.md")).toBe("theirs\n");
    expect(await editor(app.page).innerText()).toContain("mine too");

    await app.page.getByRole("button", { name: "Keep my changes" }).click();
    await expect.poll(() => app.read("Doc.md")).toBe("base\nmine too");
    await expect.poll(() => question(app).count()).toBe(0);

    // The text not chosen can still be had back.
    await restore(app, 1);
    await expect.poll(() => app.read("Doc.md")).toBe("theirs\n");
  });

  it("keeps the typing in the history when an earlier version is restored instead", async () => {
    const app = await typedWhileChanged("first ");
    // The other program's text is the newest version: it is in the file.
    await restore(app, 1);
    await expect.poll(() => app.read("Doc.md")).toBe("base\nfirst ");
    await restore(app, 1);
    await expect.poll(() => app.read("Doc.md")).toBe("base\nfirst mine");
  });

  it("shows the other text when the user reloads", async () => {
    const app = await typedWhileChanged();
    await app.page.getByRole("button", { name: "Reload from disk" }).click();
    await app.page.getByRole("button", { name: "Reload and discard" }).click();
    await expect.poll(() => editor(app.page).innerText()).toContain("theirs");
    expect(await app.read("Doc.md")).toBe("theirs\n");
  });

  it("keeps the typing in a file beside it when Compose quits first", async () => {
    const app = await typedWhileChanged();
    await app.page.evaluate(() =>
      (window as unknown as { __e2e: { emit(event: string, payload: unknown): void } }).__e2e.emit("save-before-quit", null),
    );
    await expect.poll(() => app.calls.some(({ cmd }) => cmd === "quit_saved")).toBe(true);
    await app.bridge.quit();
    expect(await app.list()).toEqual(["Doc (unsaved changes).md", "Doc.md"]);
    expect(await app.read("Doc (unsaved changes).md")).toBe("base\nmine");
    expect(await app.read("Doc.md")).toBe("theirs\n");
  });
});
