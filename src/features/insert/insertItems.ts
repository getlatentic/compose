import type { EditorView } from "@codemirror/view";
import { blockCommands } from "@latentic/live-markdown";
import { Braces, ClipboardList, CodeXml, Minus, Omega, Sigma, Table, Workflow } from "lucide-react";

import type { IconMenuItem } from "../shared/IconMenu";
import { openFormulaPanel } from "./formulaPanelStore";
import { openHtmlPanel } from "./htmlPanelStore";

export interface InsertItem extends IconMenuItem {
  /** Other words a person may type for it after the `/`. */
  readonly words: readonly string[];
  readonly run: (view: EditorView) => void;
}

const command = (run: (view: EditorView) => boolean) => (view: EditorView) => {
  run(view);
  view.focus();
};

const FORMULA: InsertItem = { key: "formula", label: "Formula", hint: "/formula", words: ["math", "latex", "equation"], Icon: Sigma, run: (view) => openFormulaPanel(view, "formula") };
const SYMBOL: InsertItem = { key: "symbol", label: "Symbol", hint: "/symbol", words: ["greek", "math", "sign"], Icon: Omega, run: (view) => openFormulaPanel(view, "symbol") };
// A new form has the caret in its first question, so the editor does not take it.
const FORM: InsertItem = { key: "form", label: "Form", hint: "/form", words: ["questions", "template", "input", "fields", "textarea"], Icon: ClipboardList, run: (view) => void blockCommands.insertForm(view) };
const DIAGRAM: InsertItem = { key: "diagram", label: "Diagram", hint: "/diagram", words: ["mermaid", "flowchart", "chart"], Icon: Workflow, run: command(blockCommands.insertDiagram) };
const TABLE: InsertItem = { key: "table", label: "Table", hint: "/table", words: ["grid", "rows"], Icon: Table, run: command(blockCommands.insertTable) };
const CODE: InsertItem = { key: "code", label: "Code", hint: "/code", words: ["snippet"], Icon: Braces, run: command(blockCommands.insertCodeBlock) };
const HTML: InsertItem = { key: "html", label: "HTML", hint: "/html", words: ["web", "page"], Icon: CodeXml, run: openHtmlPanel };
const DIVIDER: InsertItem = { key: "divider", label: "Divider", hint: "/divider", words: ["line", "rule"], Icon: Minus, run: command(blockCommands.insertDivider) };

/** What can be put in a note, in the groups the menus show. */
export const INSERT_GROUPS: readonly (readonly InsertItem[])[] = [
  [FORMULA, SYMBOL],
  [FORM, DIAGRAM, TABLE, CODE, HTML, DIVIDER],
];

/** The items whose name, or another word for them, starts with `query`. Those
 *  found by their name come first. */
export function insertItemsFor(query: string): readonly InsertItem[] {
  const typed = query.toLowerCase();
  const items = INSERT_GROUPS.flat();
  const named = items.filter(({ key }) => key.startsWith(typed));
  const known = items.filter((item) => !named.includes(item) && item.words.some((word) => word.startsWith(typed)));
  return [...named, ...known];
}
