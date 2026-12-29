import { StateEffect, StateField, type EditorState, type Transaction } from "@codemirror/state";
import { treeAt } from "@latentic/live-markdown";

import { insertItemsFor, type InsertItem } from "./insertItems";

/** A `/` typed on an empty line, and the word after it. */
export interface SlashQuery {
  readonly from: number;
  readonly items: readonly InsertItem[];
  /** The item Enter takes. */
  readonly index: number;
}

const WORD = /^\/([a-z]*)$/i;
const CODE = /^(?:FencedCode|CodeBlock|CodeText)$/;

export const moveInSlash = StateEffect.define<number>();
export const closeSlash = StateEffect.define<null>();

function isInCode(state: EditorState, pos: number): boolean {
  for (let node: ReturnType<ReturnType<typeof treeAt>["resolveInner"]> | null = treeAt(state, pos).resolveInner(pos, -1); node; node = node.parent) {
    if (CODE.test(node.name)) return true;
  }
  return false;
}

/** What the line of the caret asks for; null for a line that is no `/word`. */
function queryAt(state: EditorState, index: number): SlashQuery | null {
  const { head, empty } = state.selection.main;
  const line = state.doc.lineAt(head);
  const word = WORD.exec(line.text.trim());
  if (!empty || !word || head !== line.to) return null;
  const items = insertItemsFor(word[1]);
  return items.length > 0 ? { from: line.from + line.text.indexOf("/"), items, index: Math.min(index, items.length - 1) } : null;
}

function opened(tr: Transaction): SlashQuery | null {
  if (!tr.docChanged || !tr.isUserEvent("input.type")) return null;
  const { state } = tr;
  const query = queryAt(state, 0);
  const isJustTyped = query !== null && state.selection.main.head === query.from + 1;
  return isJustTyped && !isInCode(state, query.from) ? query : null;
}

/** Open from the `/` until the caret leaves the word, or no item has it. */
export const slashQuery = StateField.define<SlashQuery | null>({
  create: () => null,
  update(query, tr) {
    if (tr.effects.some((effect) => effect.is(closeSlash))) return null;
    if (!query) return opened(tr);
    const step = tr.effects.reduce((sum, effect) => (effect.is(moveInSlash) ? sum + effect.value : sum), 0);
    if (step !== 0) return { ...query, index: (query.index + step + query.items.length) % query.items.length };
    return tr.docChanged || tr.selection ? queryAt(tr.state, tr.docChanged ? 0 : query.index) : query;
  },
});
