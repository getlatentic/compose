import type { Page } from "playwright";
import type { ComposeApp } from "./app";

const MOD = "Meta";

/** The note's editor, the page a user types into. */
export function editor(page: Page) {
  return page.locator(".cm-content").first();
}

export async function openNote(app: ComposeApp, name: string): Promise<void> {
  const tab = app.page.getByRole("tab", { name });
  if (!(await tab.count())) await app.page.getByRole("button", { name, exact: true }).click();
  await app.page.waitForSelector(".cm-content");
}

/** Put the caret at the end of the 1-based document line `line`. */
export async function caretToLineEnd(page: Page, line: number): Promise<void> {
  await editor(page).click();
  await page.keyboard.press(`${MOD}+ArrowUp`);
  for (let i = 1; i < line; i++) await page.keyboard.press("ArrowDown");
  await page.keyboard.press("End");
}

export async function caretToDocEnd(page: Page): Promise<void> {
  await editor(page).click();
  await page.keyboard.press(`${MOD}+ArrowDown`);
  await page.keyboard.press("End");
}

/** The markers the user sees beside list items, in order ("1.", "2.", …). */
export async function visibleOrderedMarkers(page: Page): Promise<string[]> {
  return (await page.locator(".cm-ordered-marker").allInnerTexts()).map((text) => text.trim());
}

/** Save and return what is on disk once it has stopped changing. */
export async function diskAfterSave(app: ComposeApp, relative: string): Promise<string> {
  await app.page.keyboard.press(`${MOD}+s`);
  await app.page.waitForTimeout(600);
  return app.read(relative);
}

/** Select `length` characters of document line `line`, starting at 0-based column `column`. */
export async function selectInLine(page: Page, line: number, column: number, length: number): Promise<void> {
  await editor(page).click();
  await page.keyboard.press(`${MOD}+ArrowUp`);
  for (let i = 1; i < line; i++) await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Home");
  for (let i = 0; i < column; i++) await page.keyboard.press("ArrowRight");
  for (let i = 0; i < length; i++) await page.keyboard.press("Shift+ArrowRight");
}
