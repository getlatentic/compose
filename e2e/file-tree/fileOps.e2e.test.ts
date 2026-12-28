import { describe, expect, it } from "vitest";
import { modal } from "../support/app";
import { caretToDocEnd } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

describe("creating", () => {
  it("New note makes a note on disk and shows it in the tree", async () => {
    const app = await launch({ files: { "Alpha.md": "# Alpha\n" } });
    await app.page.waitForSelector(".cm-content");
    await app.page.getByRole("button", { name: "New", exact: true }).click();
    await app.page.getByRole("menuitem", { name: /New note/ }).click();

    await expect.poll(() => app.list()).toEqual(["Alpha.md", "untitled-1.md"]);
    await expect.poll(() => app.row("untitled-1.md").isVisible()).toBe(true);
    expect(await app.read("Alpha.md")).toBe("# Alpha\n");
  });

  it("New folder makes a folder on disk and shows it in the tree", async () => {
    const app = await launch({ files: { "Alpha.md": "# Alpha\n" } });
    await app.page.waitForSelector(".cm-content");
    await app.page.getByRole("button", { name: "New", exact: true }).click();
    await app.page.getByRole("menuitem", { name: /New folder/ }).click();
    await modal(app.page).locator("input").fill("Projects");
    await modal(app.page).getByRole("button", { name: /^(Create|OK|Add|New folder)$/ }).click();

    await expect.poll(() => app.list()).toEqual(["Alpha.md", "Projects"]);
    await expect.poll(() => app.row("Projects").isVisible()).toBe(true);
  });
});

describe("renaming", () => {
  async function rename(app: Awaited<ReturnType<typeof launch>>, from: string, to: string) {
    await app.chooseFromRowMenu(app.row(from), "Rename…");
    await modal(app.page).locator("#rename-input").fill(to);
    await modal(app.page).getByRole("button", { name: "Rename", exact: true }).click();
  }

  it("renames a note on disk, in the tree and in its tab, keeping the text", async () => {
    const app = await launch({ files: { "Alpha.md": "# Alpha\n\nbody\n", "Other.md": "x\n" } });
    await app.page.waitForSelector(".cm-content");
    await rename(app, "Alpha.md", "Beta");

    await expect.poll(() => app.list()).toEqual(["Beta.md", "Other.md"]);
    expect(await app.read("Beta.md")).toBe("# Alpha\n\nbody\n");
    await expect.poll(() => app.row("Beta.md").isVisible()).toBe(true);
    await expect.poll(() => app.row("Alpha.md").count()).toBe(0);
    await expect.poll(() => app.page.getByRole("tab", { name: "Beta.md" }).isVisible()).toBe(true);
  });

  it("renames when only the letter case changes (note.md to Note.md)", async () => {
    const app = await launch({ files: { "note.md": "keep me\n" } });
    await app.page.waitForSelector(".cm-content");
    await rename(app, "note.md", "Note");

    // `list` reads directory entries, so a rename that kept the old case would show here.
    await expect.poll(() => app.list()).toEqual(["Note.md"]);
    expect(await app.read("Note.md")).toBe("keep me\n");
    await expect.poll(() => app.row("Note.md").isVisible()).toBe(true);
    await expect.poll(() => app.row("note.md").count()).toBe(0);
  });

  it("refuses a rename onto another note and changes nothing", async () => {
    const app = await launch({ files: { "Alpha.md": "a\n", "Beta.md": "b\n" } });
    await app.page.waitForSelector(".cm-content");
    await rename(app, "Alpha.md", "Beta");

    await app.page.waitForTimeout(500);
    expect(await app.read("Alpha.md")).toBe("a\n");
    expect(await app.read("Beta.md")).toBe("b\n");
    expect(await app.list()).toEqual(["Alpha.md", "Beta.md"]);
  });
});

describe("deleting", () => {
  async function confirmDelete(app: Awaited<ReturnType<typeof launch>>, row: string, label: string) {
    await app.chooseFromRowMenu(app.row(row), label);
    await modal(app.page).getByRole("button", { name: /^Delete/ }).click();
  }

  it("moves a note to the trash: gone from disk and tree, others untouched", async () => {
    const app = await launch({ files: { "Alpha.md": "# Alpha\n", "Keep.md": "keep\n" } });
    await app.page.waitForSelector(".cm-content");
    await confirmDelete(app, "Alpha.md", "Delete");

    await expect.poll(() => app.list()).toEqual(["Keep.md"]);
    await expect.poll(() => app.row("Alpha.md").count()).toBe(0);
    await expect.poll(() => app.row("Keep.md").isVisible()).toBe(true);
    const trashed = await app.trashed();
    expect(trashed).toHaveLength(1);
    expect(trashed[0]).toMatch(/-Alpha\.md$/);
  });

  it("moves a folder and its notes to the trash", async () => {
    const app = await launch({ files: { "Docs/B.md": "b\n", "Docs/C.md": "c\n", "Keep.md": "k\n" } });
    await app.page.waitForSelector(".cm-content");
    await confirmDelete(app, "Docs", "Delete folder");

    await expect.poll(() => app.list()).toEqual(["Keep.md"]);
    await expect.poll(() => app.row("Docs").count()).toBe(0);
    expect((await app.trashed()).some((name) => name.endsWith("-Docs"))).toBe(true);
  });

  it("keeps unsaved edits: the trashed copy and the history hold what was typed", async () => {
    const app = await launch({ files: { "Draft.md": "start\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToDocEnd(app.page);
    await app.page.keyboard.type("unsaved words");
    expect(await app.read("Draft.md")).toBe("start\n");

    await confirmDelete(app, "Draft.md", "Delete");
    await expect.poll(() => app.exists("Draft.md")).toBe(false);

    const [trashedName] = await app.trashed();
    expect(trashedName).toMatch(/-Draft\.md$/);
    const trashRoot = `${app.root}/profile/data/trash`;
    const { readFile, readdir } = await import("node:fs/promises");
    const [vault] = await readdir(trashRoot);
    const kept = await readFile(`${trashRoot}/${vault}/${trashedName}`, "utf8");
    expect(kept).toContain("unsaved words");

    const versions = await app.bridge.mustCall<{ revisionId: string }[]>("workspace_list_versions", {
      workspaceId: app.workspaceId,
      relativePath: "Draft.md",
    });
    expect(versions.length).toBeGreaterThan(0);

    // Recovery: the newest version restores the note, with the unsaved text, to its place.
    await app.bridge.mustCall("workspace_restore_version", {
      workspaceId: app.workspaceId,
      relativePath: "Draft.md",
      revisionId: versions[0].revisionId,
    });
    expect(await app.read("Draft.md")).toContain("unsaved words");
  });

  it("Undo on the toast brings back a note with its unsaved edits, in the tree and on disk", async () => {
    const app = await launch({ files: { "Draft.md": "start\n", "Keep.md": "k\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToDocEnd(app.page);
    await app.page.keyboard.type("unsaved words");

    await confirmDelete(app, "Draft.md", "Delete");
    await expect.poll(() => app.exists("Draft.md")).toBe(false);
    await app.page.getByRole("button", { name: "Undo" }).click();

    await expect.poll(() => app.exists("Draft.md")).toBe(true);
    expect(await app.read("Draft.md")).toContain("unsaved words");
    await expect.poll(() => app.row("Draft.md").count()).toBe(1);
    expect(await app.read("Keep.md")).toBe("k\n");
  });

  it("an untouched note is restorable too, and no Undo is offered before a delete", async () => {
    const app = await launch({ files: { "Alpha.md": "# Alpha\n" } });
    await app.page.waitForSelector(".cm-content");
    expect(await app.page.getByRole("button", { name: "Undo" }).count()).toBe(0);

    await confirmDelete(app, "Alpha.md", "Delete");
    await app.page.getByRole("button", { name: "Undo" }).click();

    await expect.poll(() => app.exists("Alpha.md")).toBe(true);
    expect(await app.read("Alpha.md")).toBe("# Alpha\n");
  });

  it("Undo on the toast brings a folder back with its nested notes", async () => {
    const app = await launch({ files: { "Docs/B.md": "b\n", "Docs/deep/C.md": "c\n", "Keep.md": "k\n" } });
    await app.page.waitForSelector(".cm-content");
    await confirmDelete(app, "Docs", "Delete folder");
    await expect.poll(() => app.list()).toEqual(["Keep.md"]);
    await app.page.getByRole("button", { name: "Undo" }).click();

    await expect.poll(() => app.exists("Docs/deep/C.md")).toBe(true);
    expect(await app.read("Docs/B.md")).toBe("b\n");
    await expect.poll(() => app.row("Docs").count()).toBe(1);
  });

  it("Undo of a folder delete leaves a folder made since untouched and says why", async () => {
    const app = await launch({ files: { "Docs/B.md": "b\n", "Keep.md": "k\n" } });
    await app.page.waitForSelector(".cm-content");
    await confirmDelete(app, "Docs", "Delete folder");
    await expect.poll(() => app.list()).toEqual(["Keep.md"]);
    await app.write("Docs/New.md", "new\n");
    await app.page.getByRole("button", { name: "Undo" }).click();

    await app.page.getByText("Could not undo").waitFor();
    expect(await app.read("Docs/New.md")).toBe("new\n");
    expect(await app.exists("Docs/B.md")).toBe(false);
  });
});
