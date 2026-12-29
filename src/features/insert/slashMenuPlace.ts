import type { EditorView } from "@codemirror/view";

import { slashQuery } from "./slashQuery";
import type { OpenSlashMenu } from "./slashMenuStore";

/** The menu to show for `view` now, with where its line is on the screen. */
export function slashMenuStoreOf(view: EditorView): OpenSlashMenu | null {
  const query = view.state.field(slashQuery, false);
  const line = query ? view.coordsAtPos(query.from) : null;
  return query && line ? { view, items: query.items, index: query.index, line: { left: line.left, top: line.top, bottom: line.bottom } } : null;
}
