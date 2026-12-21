import { describe, expect, it } from "vitest";
import type { ComposeApp } from "../support/app";
import { useCompose } from "../support/session";

const launch = useCompose();

interface Stored {
  items: { preview: string; pinned: boolean }[];
}

const drafts = (app: ComposeApp) => app.bridge.mustCall<{ body: string }[]>("quick_notes");
const stored = (app: ComposeApp) => app.bridge.mustCall<Stored>("clipboard_history", { query: "" });

/** A window with history on and two copies kept, open on the Clipboard tab. */
async function openClipboard() {
  const app = await launch({ files: { "Existing.md": "x\n" }, entry: "capture.html" });
  await app.bridge.mustCall("clipboard_set_enabled", { enabled: true });
  await app.bridge.mustCall("e2e_seed_clipboard", { text: "alpha snippet" });
  await app.bridge.mustCall("e2e_seed_clipboard", { text: "beta snippet" });
  await app.page.getByRole("tab", { name: "Clipboard" }).click();
  return app;
}

const options = (app: ComposeApp) => app.page.getByRole("listbox", { name: "Copied lately" }).getByRole("option");

describe("clipboard view", () => {
  it("lists the copies kept, newest first", async () => {
    const app = await openClipboard();
    await expect.poll(() => options(app).count()).toBe(2);
    const first = await options(app).first().innerText();
    expect(first).toContain("beta snippet");
    expect(await options(app).last().innerText()).toContain("alpha snippet");
  });

  it("search narrows the list and clearing it brings every copy back", async () => {
    const app = await openClipboard();
    await expect.poll(() => options(app).count()).toBe(2);
    await app.page.getByRole("searchbox", { name: "Search what you copied" }).fill("alpha");
    await expect.poll(() => options(app).count()).toBe(1);
    expect(await options(app).first().innerText()).toContain("alpha snippet");

    await app.page.getByRole("searchbox", { name: "Search what you copied" }).fill("");
    await expect.poll(() => options(app).count()).toBe(2);
  });

  it("pins a copy and forgets another; the history on disk agrees", async () => {
    const app = await openClipboard();
    await expect.poll(() => options(app).count()).toBe(2);
    await options(app).filter({ hasText: "alpha snippet" }).hover();
    await options(app).filter({ hasText: "alpha snippet" }).getByRole("button", { name: "Pin" }).click();
    await expect.poll(async () => (await stored(app)).items.find((i) => i.preview === "alpha snippet")?.pinned).toBe(true);
    expect((await stored(app)).items.find((i) => i.preview === "beta snippet")?.pinned).toBe(false);

    await options(app).filter({ hasText: "beta snippet" }).hover();
    await options(app).filter({ hasText: "beta snippet" }).getByRole("button", { name: "Forget" }).click();
    await expect.poll(async () => (await stored(app)).items.map((i) => i.preview)).toEqual(["alpha snippet"]);
    await expect.poll(() => options(app).count()).toBe(1);
  });

  it("starts a quick note from a copy: the draft holds its text and nothing is filed yet", async () => {
    const app = await openClipboard();
    await expect.poll(() => options(app).count()).toBe(2);
    await options(app).filter({ hasText: "alpha snippet" }).hover();
    await options(app).filter({ hasText: "alpha snippet" }).getByRole("button", { name: "New note from this" }).click();

    await expect.poll(async () => (await drafts(app)).map((note) => note.body)).toEqual(["alpha snippet"]);
    expect(await app.page.getByRole("tab", { name: "Notes" }).getAttribute("aria-selected")).toBe("true");
    expect(await app.list()).toEqual(["Existing.md"]);
  });
});
