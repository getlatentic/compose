import { formulaEditing, type MarkdownExtension } from "@latentic/live-markdown";

import { changeFormula, closedWithEditor } from "./formulaPanelStore";
import { formulaPlace } from "./formulaPlace";
import { slashMenu } from "./slashMenuKeys";

/** What a note needs for the Insert menus and the formula panel. */
export const insertExtensions: readonly MarkdownExtension[] = [
  formulaEditing(changeFormula),
  { name: "@compose/insert", version: "0.1.0", description: "The / menu, and where the open formula goes.", extensions: [formulaPlace, closedWithEditor, slashMenu] },
];
