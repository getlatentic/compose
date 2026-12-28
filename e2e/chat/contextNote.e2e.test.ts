import { describe, expect, it } from "vitest";
import { useCompose } from "../support/session";

const launch = useCompose();

describe("the note a new chat starts with", () => {
  it("is named as another note's once a different one is opened, and as the open one on return", async () => {
    const app = await launch({ files: { "Alpha.md": "# Alpha\n", "Beta.md": "# Beta\n" } });
    const hint = app.page.locator(".chat-empty__hint");
    await app.row("Alpha.md").click();
    await app.page.getByRole("button", { name: "New chat" }).first().click();
    await expect.poll(() => hint.innerText()).toContain("Alpha.md — the file you’re viewing.");

    await app.row("Beta.md").click();
    await expect.poll(() => hint.innerText()).toContain("Alpha.md, not the file you’re viewing. Choose Add this file");
    expect(await app.page.getByRole("button", { name: "Summarize Alpha.md" }).count()).toBe(1);

    await app.row("Alpha.md").click();
    await expect.poll(() => hint.innerText()).toContain("Alpha.md — the file you’re viewing.");
  });
});
