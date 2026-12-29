import { Prec, type Extension } from "@codemirror/state";
import { EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";

import type { InsertItem } from "./insertItems";
import { slashMenuStoreOf } from "./slashMenuPlace";
import { closeSlash, moveInSlash, slashQuery } from "./slashQuery";
import { useSlashMenuStore } from "./slashMenuStore";

/** Takes the `/word` off the line and puts the item in its place. */
export function takeSlashItem(view: EditorView, item: InsertItem): void {
  const query = view.state.field(slashQuery, false);
  if (!query) return;
  view.dispatch({
    changes: { from: query.from, to: view.state.selection.main.head },
    effects: closeSlash.of(null),
    userEvent: "delete.slash",
  });
  item.run(view);
}

/** The item under the pointer is the one Enter takes. */
export function chooseSlashItem(view: EditorView, item: InsertItem): void {
  const query = view.state.field(slashQuery, false);
  if (query) view.dispatch({ effects: moveInSlash.of(query.items.indexOf(item) - query.index) });
}

function onKey(event: KeyboardEvent, view: EditorView): boolean {
  const query = view.state.field(slashQuery, false);
  if (!query || event.isComposing || event.metaKey || event.ctrlKey || event.altKey) return false;
  const actions: Record<string, (() => void) | undefined> = {
    ArrowDown: () => view.dispatch({ effects: moveInSlash.of(1) }),
    ArrowUp: () => view.dispatch({ effects: moveInSlash.of(-1) }),
    Escape: () => view.dispatch({ effects: closeSlash.of(null) }),
    Enter: () => takeSlashItem(view, query.items[query.index]),
    Tab: () => takeSlashItem(view, query.items[query.index]),
  };
  const action = event.shiftKey ? undefined : actions[event.key];
  if (!action) return false;
  event.preventDefault();
  action();
  return true;
}

/** Shows the menu under the line while a `/word` is being typed. */
const shownMenu = ViewPlugin.fromClass(
  class {
    constructor(private readonly view: EditorView) {}

    update(update: ViewUpdate): void {
      const query = update.state.field(slashQuery);
      if (query !== update.startState.field(slashQuery) || (query && update.geometryChanged)) this.show();
    }

    readonly show = (): void => {
      this.view.requestMeasure({ key: this, read: slashMenuStoreOf, write: (open) => useSlashMenuStore.setState({ open }) });
    };

    destroy(): void {
      if (useSlashMenuStore.getState().open?.view === this.view) useSlashMenuStore.setState({ open: null });
    }
  },
);

export const slashMenu: Extension = [
  slashQuery,
  shownMenu,
  // In front of the editor's own Enter, Tab and arrows.
  Prec.highest(
    EditorView.domEventHandlers({
      keydown: onKey,
      blur: (_event, view) => {
        if (view.state.field(slashQuery, false)) view.dispatch({ effects: closeSlash.of(null) });
        return false;
      },
    }),
  ),
];
