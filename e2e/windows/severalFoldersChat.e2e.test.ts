import { describe, expect, it } from "vitest";
import type { ComposeApp } from "../support/app";
import { editor } from "../support/editor";
import { useCompose } from "../support/session";
import { named, twoFolders } from "../support/twoFolders";

const launch = useCompose();

const chatTab = (app: ComposeApp) => app.page.getByRole("tab", { name: "Chat" });
const listed = (app: ComposeApp) => app.page.locator(".conv-row__main");
const panel = (app: ComposeApp) => app.page.locator(".chat-panel");
const goTo = async (app: ComposeApp, note: string, text: string) => {
  await app.row(note).click();
  await expect.poll(() => editor(app.page).innerText()).toContain(text);
};

/** Two folders, each with a conversation from before. */
async function withChats(): Promise<ComposeApp> {
  const app = await twoFolders(launch);
  const list = (await app.bridge.mustCall("workspace_list", {})) as { workspaces: { id: string; path: string }[] };
  for (const [name, content] of [["workspace", "About the plan"], ["reading", "About the book"]]) {
    const { id: workspaceId } = list.workspaces.find(({ path }) => path.endsWith(`/${name}`))!;
    const messages = [{ messageId: `m-${name}`, role: "user", content, createdAt: 0 }];
    await app.bridge.mustCall("conversation_save", { workspaceId, conversationId: `talk-${name}`, messages, contextFiles: [] });
  }
  await app.page.reload();
  await named(app, "reading").waitFor();
  return app;
}

describe("the chat of a window with two folders", () => {
  it("lists the conversations of both, each with its folder", async () => {
    const app = await withChats();
    await chatTab(app).click();
    await expect.poll(async () => (await listed(app).allInnerTexts()).sort()).toEqual(["About the book\nreading", "About the plan\nworkspace"]);
  });

  it("opens one of the other folder, and leaves the user in their note", async () => {
    const app = await withChats();
    await goTo(app, "Doc.md", "base");
    await chatTab(app).click();
    await listed(app).filter({ hasText: "About the book" }).click();
    await expect.poll(() => panel(app).innerText()).toContain("About the book");
    expect(await editor(app.page).innerText()).toContain("base");
  });

  it("stays while the user goes between notes, until they start a new one", async () => {
    const app = await withChats();
    await goTo(app, "Doc.md", "base");
    await chatTab(app).click();
    await listed(app).filter({ hasText: "About the plan" }).click();
    await expect.poll(() => panel(app).innerText()).toContain("About the plan");
    await app.page.getByRole("tab", { name: "Notes", exact: true }).click();
    await goTo(app, "Else.md", "other folder");
    expect(await panel(app).innerText()).toContain("About the plan");
    await panel(app).getByRole("button", { name: "New chat" }).click();
    await expect.poll(() => panel(app).innerText()).toContain("Else.md — the file you’re viewing");
  });

  it("takes a note of the other folder, and lets go of it when it is deleted", async () => {
    const app = await twoFolders(launch);
    await goTo(app, "Doc.md", "base");
    await app.page.getByRole("button", { name: "New chat" }).first().click();
    await goTo(app, "Else.md", "other folder");
    await panel(app).getByRole("button", { name: "Add this file" }).click();
    const chips = panel(app).locator(".chat-context-chip");
    await expect.poll(() => chips.allInnerTexts()).toEqual(["Doc.md", "Else.md"]);
    expect(await panel(app).locator(".chat-context-chip--missing").count()).toBe(0);
    await app.chooseFromRowMenu(app.row("Else.md"), "Delete");
    await app.page.getByRole("button", { name: "Delete", exact: true }).last().click();
    await expect.poll(() => chips.allInnerTexts()).toEqual(["Doc.md"]);
  });
});
