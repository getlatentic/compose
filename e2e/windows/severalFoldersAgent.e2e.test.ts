import { existsSync } from "node:fs";
import { describe, expect, it } from "vitest";
import type { ComposeApp } from "../support/app";
import { editor } from "../support/editor";
import { useCompose } from "../support/session";
import { twoFolders } from "../support/twoFolders";

const launch = useCompose();

const READING = { "Doc.md": "the other doc\n", "Else.md": "other folder\n" };
const panel = (app: ComposeApp) => app.page.locator(".chat-panel");
const start = async (reviewEdits: boolean) => {
  const app = await twoFolders(launch, READING, { agent: { reviewEdits } });
  await app.row("Else.md").click();
  await expect.poll(() => editor(app.page).innerText()).toContain("other folder");
  await app.page.getByRole("button", { name: "New chat" }).first().click();
  return app;
};
/** Sends `message` and waits until the agent has answered `said`. */
async function ask(app: ComposeApp, message: string, said: string) {
  await panel(app).getByRole("textbox", { name: "Message your assistant" }).fill(message);
  await panel(app).getByRole("button", { name: "Send message" }).click();
  await expect.poll(() => panel(app).innerText(), { timeout: 10_000 }).toContain(said);
}

describe("the assistant of a window with two folders", () => {
  it("is given the notes of both, and told which one the user is in", async () => {
    const app = await start(true);
    await app.agent.willDo({ say: "Read them." });
    await ask(app, "What is here?", "Read them.");
    const { cwd, notes, prompt } = await app.agent.saw();
    expect(notes).toEqual({
      "reading/Doc.md": "the other doc\n",
      "reading/Else.md": "other folder\n",
      "workspace/Doc.md": "base\n",
      "workspace/Plan.md": "plan\n",
    });
    expect(prompt).toContain("`workspace`, `reading`");
    expect(prompt).toContain("reading/Else.md");
    expect(prompt).not.toContain(app.root);
    await expect.poll(() => existsSync(cwd)).toBe(false);
  });

  it("proposes changes in both, and each goes where it belongs once accepted", async () => {
    const app = await start(true);
    await app.agent.willDo({ write: { "reading/Doc.md": "read\n", "workspace/Doc.md": "planned\n" }, say: "Changed both." });
    await ask(app, "Change them", "Changed both.");
    const paths = panel(app).locator(".suggestion__path");
    await expect.poll(async () => (await paths.allInnerTexts()).sort()).toEqual(["reading › Doc.md", "workspace › Doc.md"]);
    expect([await app.read("Doc.md"), await app.read("../reading/Doc.md")]).toEqual(["base\n", "the other doc\n"]);

    const card = panel(app).locator(".suggestion").filter({ hasText: "reading › Doc.md" });
    await card.getByRole("button", { name: "Accept" }).click();
    await expect.poll(() => app.read("../reading/Doc.md")).toBe("read\n");
    expect(await app.read("Doc.md")).toBe("base\n");
    await card.getByRole("button", { name: "reading › Doc.md" }).click();
    await expect.poll(() => editor(app.page).innerText()).toContain("read");
  });

  it("goes on from the proposals still waiting", async () => {
    const app = await start(true);
    await app.agent.willDo({ write: { "reading/Doc.md": "first try\n" }, say: "Tried." });
    await ask(app, "Change it", "Tried.");
    await panel(app).locator(".suggestion").waitFor();
    await app.agent.willDo({ say: "Looked again." });
    await ask(app, "Look at it", "Looked again.");
    expect((await app.agent.saw()).notes["reading/Doc.md"]).toBe("first try\n");
  });

  it("changes both at once where the user asked for no review", async () => {
    const app = await start(false);
    await app.agent.willDo({
      write: { "reading/New.md": "new\n", "workspace/Doc.md": "planned\n" },
      remove: ["workspace/Plan.md"],
      say: "Changed both.",
    });
    await ask(app, "Change them", "Changed both.");
    await expect.poll(() => app.read("../reading/New.md").catch(() => "")).toBe("new\n");
    await expect.poll(() => app.read("Doc.md")).toBe("planned\n");
    await expect.poll(() => existsSync(`${app.workspaceDir}/Plan.md`)).toBe(false);
    await app.row("New.md").waitFor();
    await expect.poll(() => panel(app).locator(".applied__path").allInnerTexts()).toHaveLength(3);
  });

  it("undoes nothing the user did while it worked", async () => {
    const app = await start(false);
    await app.agent.willDo({
      isHeld: true,
      write: { "reading/New.md": "new\n", "workspace/Doc.md": "the agent's\n", "summary.md": "of both\n" },
      say: "Changed both.",
    });
    await panel(app).getByRole("textbox", { name: "Message your assistant" }).fill("Change them");
    await panel(app).getByRole("button", { name: "Send message" }).click();
    await expect.poll(() => app.agent.hasRead(), { timeout: 10_000 }).toBe(true);

    await editor(app.page).click();
    await app.page.keyboard.press("Meta+ArrowDown");
    await app.page.keyboard.type("typed meanwhile");
    await expect.poll(() => app.read("../reading/Else.md"), { timeout: 5_000 }).toContain("typed meanwhile");
    await app.write("../reading/Mine.md", "made meanwhile\n");
    await app.write("Doc.md", "the user's\n");
    await app.agent.goOn();
    await expect.poll(() => panel(app).innerText(), { timeout: 10_000 }).toContain("Changed both.");

    await expect.poll(() => app.read("../reading/New.md").catch(() => "")).toBe("new\n");
    await expect.poll(() => app.read("../reading/summary.md").catch(() => "")).toBe("of both\n");
    expect(await app.read("../reading/Else.md")).toContain("typed meanwhile");
    expect(await app.read("../reading/Mine.md")).toBe("made meanwhile\n");
    expect(await app.read("Doc.md")).toBe("the user's\n");
    await expect.poll(() => panel(app).locator(".suggestion__path").allInnerTexts()).toEqual(["workspace › Doc.md"]);
  });

  it("asks again before it replaces what was typed after it proposed", async () => {
    const app = await start(true);
    await app.agent.willDo({ write: { "reading/Else.md": "the agent's\n" }, say: "Proposed." });
    await ask(app, "Change it", "Proposed.");
    const card = panel(app).locator(".suggestion");
    await editor(app.page).click();
    await app.page.keyboard.press("Meta+ArrowDown");
    await app.page.keyboard.type("typed since");
    await card.getByRole("button", { name: "Accept" }).dblclick();
    await card.getByRole("alert").waitFor();
    expect(await app.read("../reading/Else.md")).toContain("typed since");

    // A click right after the warning is taken for the end of the first one.
    await app.page.waitForTimeout(1100);
    await card.getByRole("button", { name: "Accept" }).click();
    await expect.poll(() => app.read("../reading/Else.md")).toBe("the agent's\n");
  });

  it("keeps a note whose name it only capitalised", async () => {
    const app = await start(false);
    await app.agent.willDo({ rename: { "workspace/Plan.md": "workspace/PLAN.md" }, say: "Renamed it." });
    await app.row("Plan.md").click();
    await expect.poll(() => editor(app.page).innerText()).toContain("plan");
    await ask(app, "Capitalise it", "Renamed it.");
    await app.row("PLAN.md").waitFor();
    await expect.poll(() => app.row("Plan.md").count()).toBe(0);
    await expect.poll(() => app.page.getByRole("tab").allInnerTexts()).toContainEqual(expect.stringContaining("PLAN"));
    await editor(app.page).click();
    await app.page.keyboard.press("Meta+ArrowDown");
    await app.page.keyboard.type("typed after");
    await expect.poll(() => app.read("PLAN.md"), { timeout: 5_000 }).toContain("typed after");
  });
});
