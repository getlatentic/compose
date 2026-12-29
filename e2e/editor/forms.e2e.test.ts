import { describe, expect, it } from "vitest";
import type { ComposeApp } from "../support/app";
import { caretToDocEnd, diskAfterSave, editor } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();

async function open(note: string): Promise<ComposeApp> {
  const app = await launch({ files: { "Doc.md": note } });
  await app.page.waitForSelector(".cm-content");
  await caretToDocEnd(app.page);
  return app;
}

const press = (app: ComposeApp, name: string) => editor(app.page).getByRole("button", { name }).click();

describe("a form in a note", () => {
  it("is made from the + menu, filled in, and kept as text", async () => {
    const app = await open("Grant\n\n");
    await app.page.getByRole("button", { name: "Insert", exact: true }).click();
    await app.page.getByRole("menuitem", { name: /^Form\b/ }).click();
    await app.page.keyboard.type("Project name\nWhat will you do?");
    await editor(app.page).getByLabel("Kind of answer").nth(1).selectOption("long answer");
    await press(app, "Done");
    await app.page.keyboard.type("Reading aloud");
    await app.page.keyboard.press("Tab");
    await app.page.keyboard.type("We record\n\nTwelve classes");
    expect(await diskAfterSave(app, "Doc.md")).toBe(
      "Grant\n\n```form\nProject name: Reading aloud\nWhat will you do? (long answer):\n    We record\n\n    Twelve classes\n```\n",
    );
  });

  it("is made by typing /form", async () => {
    const app = await open("");
    await app.page.keyboard.type("/form");
    await app.page.keyboard.press("ArrowDown");
    await app.page.keyboard.press("Enter");
    await app.page.keyboard.type("Name");
    expect(await diskAfterSave(app, "Doc.md")).toBe("```form\nName:\n```\n");
  });

  it("chooses, ticks and dates with the pointer, and clears for the next time", async () => {
    const note = "```form\nSize (one of Small, Large):\nStart (date):\n[ ] I have read the rules\n```\n\nEnd";
    const app = await open(note);
    await editor(app.page).getByRole("radio", { name: "Large" }).click();
    await editor(app.page).getByLabel("Start").fill("2027-03-01");
    await editor(app.page).getByRole("checkbox", { name: "I have read the rules" }).click();
    expect(await diskAfterSave(app, "Doc.md")).toBe("```form\nSize (one of Small, Large): Large\nStart (date): 2027-03-01\n[x] I have read the rules\n```\n\nEnd");
    await press(app, "Clear answers");
    expect(await diskAfterSave(app, "Doc.md")).toBe(note);
  });

  it("keeps what is typed in a field out of the / menu and of the note's keys", async () => {
    const app = await open("```form\nName:\n```\n");
    await editor(app.page).getByLabel("Name").click();
    await app.page.keyboard.type("/form **a** ");
    expect(await app.page.getByRole("listbox", { name: "Insert" }).count()).toBe(0);
    await app.page.keyboard.press("Meta+b");
    expect(await diskAfterSave(app, "Doc.md")).toBe("```form\nName: /form **a** \n```\n");
  });

  it("is text in Raw", async () => {
    const app = await open("```form\nName: Ada\n```\n");
    await app.page.getByRole("button", { name: "Raw", exact: true }).or(app.page.getByRole("radio", { name: "Raw" })).or(app.page.getByText("Raw", { exact: true })).first().click();
    await expect.poll(() => editor(app.page).innerText()).toContain("Name: Ada");
    expect(await editor(app.page).locator(".cm-form").count()).toBe(0);
  });
});

describe("the menu of the +", () => {
  it("has one row lit, the one under the pointer or the one the keys are at", async () => {
    const app = await open("");
    await app.page.getByRole("button", { name: "Insert", exact: true }).click();
    const lit = () =>
      app.page.evaluate(() => {
        const rows = Array.from(document.querySelectorAll<HTMLElement>(".new-menu__item"));
        return rows.filter((row) => getComputedStyle(row).backgroundColor !== "rgba(0, 0, 0, 0)").map((row) => row.querySelector(".new-menu__item-label")!.textContent);
      });
    await expect.poll(lit).toEqual(["Formula"]);
    await app.page.getByRole("menuitem", { name: /^Divider/ }).hover();
    await expect.poll(lit).toEqual(["Divider"]);
    await app.page.keyboard.press("ArrowUp");
    await expect.poll(lit).toEqual(["Code"]);
  });
});
