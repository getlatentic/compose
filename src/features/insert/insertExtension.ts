import { formulaEditing, openHtmlFacet, type MarkdownExtension } from "@latentic/live-markdown";

import { changeFormula, formulaPanelExtension } from "./formulaPanelStore";
import { changeHtml, htmlPanelExtension } from "./htmlPanelStore";
import { slashMenu } from "./slashMenuKeys";

/** What a note needs for the Insert menus and the panels they open. */
export const insertExtensions: readonly MarkdownExtension[] = [
  formulaEditing(changeFormula),
  { name: "@compose/insert", version: "0.1.0", description: "The / menu, and the panels a formula and HTML are written in.", extensions: [formulaPanelExtension, htmlPanelExtension, openHtmlFacet.of(changeHtml), slashMenu] },
];
