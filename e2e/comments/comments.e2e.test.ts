import { describe, expect, it } from "vitest";
import type { ComposeApp } from "../support/app";
import { selectInLine } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

interface StoredComment {
  body: string;
  status: string;
  anchor: { selectedText: string };
}

const storedComments = (app: ComposeApp) =>
  app.bridge.mustCall<StoredComment[]>("metadata_load_comments", { workspaceId: app.workspaceId });

/** Comment on the characters of line 1 from `column`, as a user selects then clicks Comment. */
async function queueComment(app: ComposeApp, column: number, length: number, note: string) {
  await selectInLine(app.page, 1, column, length);
  await app.page.getByText("Comment", { exact: true }).first().click();
  await app.page.locator(".selection-composer__textarea").fill(note);
  await app.page.getByRole("button", { name: "Queue" }).click();
}

describe("comments panel", () => {
  it("queues a comment on selected text, then resolves and reopens it", async () => {
    const app = await launch({ files: { "Essay.md": "The quick brown fox jumps.\n" } });
    await app.page.waitForSelector(".cm-content");
    await queueComment(app, 4, 5, "Pick a livelier word");

    await app.page.getByRole("button", { name: "Show comments" }).click();
    const panel = app.page.getByRole("complementary", { name: "Comments" });
    await expect.poll(() => panel.locator(".comment-card").count()).toBe(1);
    expect(await panel.locator(".comment-card blockquote").innerText()).toBe("quick");
    expect(await panel.locator(".comment-card p").innerText()).toBe("Pick a livelier word");
    await expect.poll(async () => (await storedComments(app)).map((c) => c.status)).toEqual(["open"]);

    await panel.getByRole("button", { name: "Resolve" }).click();
    await expect.poll(() => panel.locator(".comment-card--resolved").count()).toBe(1);
    await expect.poll(async () => (await storedComments(app)).map((c) => c.status)).toEqual(["resolved"]);
    expect(await panel.locator(".comment-card:not(.comment-card--resolved)").count()).toBe(0);

    await panel.getByRole("button", { name: "Reopen" }).click();
    await expect.poll(async () => (await storedComments(app)).map((c) => c.status)).toEqual(["open"]);
    expect(await panel.locator(".comment-card--resolved").count()).toBe(0);
  });

  it("keeps a queued comment across a restart of the app", async () => {
    const app = await launch({ files: { "Essay.md": "The quick brown fox jumps.\n" } });
    await app.page.waitForSelector(".cm-content");
    await queueComment(app, 10, 5, "Which brown?");
    await expect.poll(async () => (await storedComments(app)).length).toBe(1);

    await app.page.reload();
    await app.page.waitForSelector(".cm-content");
    await app.page.getByRole("button", { name: "Show comments" }).click();
    const panel = app.page.getByRole("complementary", { name: "Comments" });
    await expect.poll(() => panel.locator(".comment-card p").allInnerTexts()).toEqual(["Which brown?"]);
  });
});
