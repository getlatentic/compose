import type { EditorView } from "@codemirror/view";
import { htmlToPut, putHtml, type HtmlBlock } from "@latentic/live-markdown";

import { insertPanelStore, type InsertProblem, type OpenInsertPanel } from "./insertPanelStore";

interface HtmlStart {
  readonly html: string;
}

export type OpenHtmlPanel = OpenInsertPanel<HtmlStart>;

const panel = insertPanelStore<HtmlStart>();

export const useHtmlPanelStore = panel.useStore;
export const htmlPanelExtension = panel.extension;
export const closeHtmlPanel = panel.close;

/** Opens the panel for new HTML, or for the block that is selected. */
export function openHtmlPanel(view: EditorView): void {
  const block = htmlToPut(view.state);
  panel.show(view, { html: block.html }, block, block.from < block.to);
}

/** Opens the panel to change `block`. */
export const changeHtml = (view: EditorView, block: HtmlBlock): void => panel.show(view, { html: block.html }, block, true);

/** Puts the HTML in the note, or says why it can not go there. */
export const insertHtml = (html: string): InsertProblem | null => panel.insert((view, place) => putHtml(view, html, place));
