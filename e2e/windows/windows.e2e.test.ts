import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import type { Page } from "playwright";
import { describe, expect, it } from "vitest";
import { modal, type ComposeApp, type LaunchOptions } from "../support/app";
import { caretToDocEnd, editor, selectInLine } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

const SAVED_BY_ITSELF = { timeout: 5000 };

/** The app with two windows on the same folder, the second from the folder menu. */
async function twoWindows(files: LaunchOptions["files"]): Promise<{ app: ComposeApp; first: Page; second: Page }> {
  const app = await launch({ files });
  await app.page.waitForSelector(".cm-content");
  const second = await app.windowOpenedBy(async () => {
    await app.page.locator(".workspace-switcher__trigger").click();
    await app.page.getByRole("menuitem", { name: "Open in New Window" }).click();
  });
  return { app, first: app.page, second };
}

async function typeAtEnd(page: Page, text: string): Promise<void> {
  await caretToDocEnd(page);
  await page.keyboard.type(text);
}

async function comment(page: Page, column: number, length: number, note: string): Promise<void> {
  await selectInLine(page, 1, column, length);
  await page.getByText("Comment", { exact: true }).first().click();
  await page.locator(".selection-composer__textarea").fill(note);
  await page.getByRole("button", { name: "Queue" }).click();
}

describe("two windows on one folder", () => {
  it("show one text of a note, whichever it is typed in", async () => {
    const { app, first, second } = await twoWindows({ "Doc.md": "base\n" });
    await typeAtEnd(first, "one ");
    await expect.poll(() => editor(second).innerText()).toContain("one");
    await typeAtEnd(second, "two");
    await expect.poll(() => editor(first).innerText()).toContain("one two");
    await expect.poll(() => app.read("Doc.md"), SAVED_BY_ITSELF).toBe("base\none two");
  });

  it("keep the comments made in each", async () => {
    const { app, first, second } = await twoWindows({ "Doc.md": "The quick brown fox.\n" });
    await comment(first, 4, 5, "from the first");
    const stored = async () => {
      const comments = await app.bridge.mustCall<{ body: string }[]>("metadata_load_comments", { workspaceId: app.workspaceId });
      return comments.map(({ body }) => body).sort();
    };
    await expect.poll(stored).toEqual(["from the first"]);
    await comment(second, 10, 5, "from the second");
    await expect.poll(stored).toEqual(["from the first", "from the second"]);
    await first.getByRole("button", { name: "Show comments" }).click();
    const panel = first.getByRole("complementary", { name: "Comments" });
    await expect.poll(() => panel.locator(".comment-card").count()).toBe(2);
  });

  it("follow a note renamed in one of them, with what was just typed in the other", async () => {
    const { app, first, second } = await twoWindows({ "Doc.md": "base\n" });
    await typeAtEnd(second, "typed");
    await app.chooseFromRowMenu(app.row("Doc.md"), "Rename…");
    await modal(first).locator("#rename-input").fill("Other");
    await modal(first).getByRole("button", { name: "Rename", exact: true }).click();
    await expect.poll(() => second.getByRole("tab", { name: "Other.md" }).count()).toBe(1);
    expect(await second.getByRole("tab", { name: "Doc.md" }).count()).toBe(0);
    await typeAtEnd(second, " more");
    await expect.poll(() => app.read("Other.md"), SAVED_BY_ITSELF).toBe("base\ntyped more");
    expect(await app.list()).toEqual(["Other.md"]);
  });

  it("take the theme chosen in one of them", async () => {
    const { first, second } = await twoWindows({ "Doc.md": "base\n" });
    const theme = (page: Page) => page.evaluate(() => JSON.stringify({ ...document.documentElement.dataset }));
    const before = await theme(second);
    await first.evaluate(() => {
      const prefs = JSON.parse(localStorage.getItem("compose.uiPrefs.v1") ?? "{}") as object;
      localStorage.setItem("compose.uiPrefs.v1", JSON.stringify({ ...prefs, theme: "dark" }));
    });
    await expect.poll(() => theme(second)).not.toBe(before);
  });
});

/** Over the 2 MB a note is read whole up to. */
const LARGE = `# Large\n\n${"A line of a long file.\n\n".repeat(100_000)}`;

describe("a large file in two windows", () => {
  const typeOnTitle = async (page: Page, text: string) => {
    await page.locator(".cm-content .cm-line").first().click();
    await page.keyboard.press("End");
    await page.keyboard.type(text);
  };
  const title = (page: Page) => page.locator(".cm-content .cm-line").first().innerText();

  it("is one text, whichever it is typed in", async () => {
    const { app, first, second } = await twoWindows({ "Large.md": LARGE });
    await typeOnTitle(first, " one");
    await expect.poll(() => title(second)).toContain("Large one");
    await typeOnTitle(second, " two");
    await expect.poll(() => title(first)).toContain("Large one two");
    const saved = LARGE.replace("# Large", "# Large one two");
    await expect.poll(async () => (await app.read("Large.md")) === saved, { timeout: 15_000 }).toBe(true);
  });

  it("keeps what one window types while the other renames it", async () => {
    const { app, first, second } = await twoWindows({ "Large.md": LARGE });
    await typeOnTitle(second, " typed");
    await app.chooseFromRowMenu(app.row("Large.md"), "Rename…");
    await modal(first).locator("#rename-input").fill("Other");
    await modal(first).getByRole("button", { name: "Rename", exact: true }).click();
    const saved = LARGE.replace("# Large", "# Large typed");
    await expect.poll(async () => (await app.exists("Other.md")) && (await app.read("Other.md")) === saved, { timeout: 15_000 }).toBe(true);
    await second.waitForTimeout(1500);
    expect(await app.list()).toEqual(["Other.md"]);
  });
});

describe("a conversation", () => {
  it("is open in one window at a time", async () => {
    const app = await launch({ files: { "Doc.md": "base\n" } });
    const message = { messageId: "m1", role: "user", content: "Is this the first draft?", createdAt: 0 };
    await app.bridge.mustCall("conversation_save", {
      workspaceId: app.workspaceId,
      conversationId: "talk",
      messages: [message],
      contextFiles: [],
    });
    await app.page.reload();
    const chat = (page: Page) => page.getByText(message.content, { exact: true }).last();
    await expect.poll(() => chat(app.page).count()).toBe(1);

    const second = await app.windowOpenedBy(async () => {
      await app.page.locator(".workspace-switcher__trigger").click();
      await app.page.getByRole("menuitem", { name: "Open in New Window" }).click();
    });
    const load = (window: string) =>
      app.bridge.call("conversation_load", { workspaceId: app.workspaceId, conversationId: "talk" }, window);
    expect(await load("main-2")).toEqual({ ok: null });
    // An export reads it, and takes it from no window.
    expect(await app.bridge.call("conversation_read", { workspaceId: app.workspaceId, conversationId: "talk" }, "main-2")).toMatchObject({ ok: { conversationId: "talk" } });
    expect(await load("main-2")).toEqual({ ok: null });
    const refused = { err: "This conversation is open in another window. Close it there first." };
    expect(await app.bridge.call("conversation_delete", { workspaceId: app.workspaceId, conversationId: "talk" }, "main-2")).toEqual(refused);

    await app.closeWindow(second);
    expect(await load("main-3")).toEqual({ ok: null });
    expect(await load("main")).toMatchObject({ ok: { conversationId: "talk" } });
  });

  it("is free for another window once its own shows another folder", async () => {
    const app = await launch({ files: { "Doc.md": "base\n" } });
    const other = join(app.root, "Elsewhere");
    await mkdir(other);
    await writeFile(join(other, "There.md"), "there\n");
    await app.bridge.mustCall("workspace_add", { path: other });
    await app.bridge.mustCall("workspace_switch", { workspaceId: app.workspaceId });
    const say = (messageId: string, content: string) => ({ messageId, role: "user", content, createdAt: 0 });
    const first = say("m1", "Is this the first draft?");
    const talk = { workspaceId: app.workspaceId, conversationId: "talk", contextFiles: [] };
    await app.bridge.mustCall("conversation_save", { ...talk, messages: [first] });
    await app.page.reload();
    const said = (text: string) => app.page.getByText(text, { exact: true }).count();
    await expect.poll(() => said(first.content)).toBeGreaterThan(0);

    const show = async (from: string, to: string) => {
      await app.page.getByRole("button", { name: from, exact: true }).click();
      await app.page.getByRole("menuitem", { name: new RegExp(`^${to}`) }).first().click();
    };
    await show("workspace", "Elsewhere");
    await expect.poll(() => editor(app.page).innerText()).toContain("there");
    const load = (window: string) => app.bridge.call("conversation_load", { workspaceId: app.workspaceId, conversationId: "talk" }, window);
    await expect.poll(() => load("main-2")).toMatchObject({ ok: { conversationId: "talk" } });

    // The other window goes on with it, then lets go: it is here again, as it now is.
    const second = say("m2", "And the second?");
    expect(await app.bridge.call("conversation_save", { ...talk, messages: [first, second] }, "main-2")).toEqual({ ok: null });
    await app.bridge.call("conversation_leave", { workspaceId: app.workspaceId }, "main-2");
    await show("Elsewhere", "workspace");
    await expect.poll(() => said(second.content)).toBeGreaterThan(0);

    // Held there on the way back, it is not shown in both.
    await show("workspace", "Elsewhere");
    await expect.poll(() => load("main-2")).toMatchObject({ ok: { conversationId: "talk" } });
    await show("Elsewhere", "workspace");
    await expect.poll(() => editor(app.page).innerText()).toContain("base");
    await expect.poll(() => app.page.locator(".chat-panel").getByText(first.content).count()).toBe(0);
  });
});

describe("the folder list", () => {
  it("keeps a folder that another window shows", async () => {
    const app = await launch({ files: { "Doc.md": "base\n" } });
    await app.page.waitForSelector(".cm-content");
    await app.write("../second/Else.md", "other folder\n");
    await app.bridge.mustCall("workspace_add", { path: `${app.root}/second` });
    await app.bridge.mustCall("workspace_switch", { workspaceId: app.workspaceId });
    await app.page.reload();
    await app.page.waitForSelector(".cm-content");

    const openMenu = () => app.page.locator(".workspace-switcher__trigger").click();
    const second = await app.windowOpenedBy(async () => {
      await openMenu();
      await app.page.getByRole("button", { name: "Open second in new window" }).click();
    });
    await expect.poll(() => editor(second).innerText()).toContain("other folder");
    expect(await editor(app.page).innerText()).toContain("base");

    await openMenu();
    await app.page.getByRole("button", { name: "Remove second from list" }).click();
    await expect.poll(() => app.page.getByText("This folder is open in another window.", { exact: false }).count()).toBe(1);
    expect(await app.page.getByRole("button", { name: "Remove second from list" }).count()).toBe(1);

    await app.closeWindow(second);
    await app.page.getByRole("button", { name: "Remove second from list" }).click();
    await expect.poll(() => app.page.getByRole("button", { name: "Remove second from list" }).count()).toBe(0);
  });
});
