import { describe, expect, it } from "vitest";
import { useCompose } from "../support/session";

const launch = useCompose();

describe("cross-file link", () => {
  it("opens the linked note in its own tab, showing its text", async () => {
    const app = await launch({
      files: {
        "Index.md": "# Index\n\nSee [the second note](Second.md) for more.\n",
        "Second.md": "# Second\n\nThe details live here.\n",
      },
    });
    await app.page.waitForSelector(".cm-content");
    await app.page.getByRole("tab", { name: "Index.md" }).waitFor();
    expect(await app.page.getByRole("tab", { name: "Second.md" }).count()).toBe(0);

    await app.page.getByText("the second note").first().click({ modifiers: ["Meta"] });

    await app.page.getByRole("tab", { name: "Second.md" }).waitFor();
    await expect.poll(() => app.page.locator(".cm-content").first().innerText()).toContain("The details live here.");
    expect(await app.page.getByRole("tab", { name: "Second.md" }).getAttribute("aria-selected")).toBe("true");
  });
});
