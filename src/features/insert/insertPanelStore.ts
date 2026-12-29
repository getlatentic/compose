import type { Extension } from "@codemirror/state";
import { ViewPlugin, type EditorView } from "@codemirror/view";
import { typeAtCaret } from "@latentic/live-markdown";
import { create, type StoreApi, type UseBoundStore } from "zustand";

import { notePlace, type Place } from "./notePlace";
import type { LineOnScreen } from "./placeByLine";

export interface OpenInsertPanel<Start> {
  /** One for each time a panel opens. */
  readonly id: number;
  readonly view: EditorView;
  /** What the panel starts with. */
  readonly start: Start;
  /** Where on the screen the thing goes. */
  readonly line: LineOnScreen;
  /** A thing of the note is being changed, not a new one written. */
  readonly isChange: boolean;
  /** The text of the note it goes in place of. */
  readonly over: string;
}

/** Why what is written did not go in: the note was changed there while the panel
 *  was open, or it can not stand there. */
export type InsertProblem = "changed" | "place";

interface PanelState<Start> {
  readonly open: OpenInsertPanel<Start> | null;
}

export interface InsertPanelStore<Start> {
  readonly useStore: UseBoundStore<StoreApi<PanelState<Start>>>;
  /** What a note needs for the panel. */
  readonly extension: Extension;
  readonly show: (view: EditorView, start: Start, place: Place, isChange: boolean) => void;
  readonly close: () => void;
  /** Puts what is written in the note with `put`, and closes the panel. With a
   *  problem the panel stays open. */
  readonly insert: (put: (view: EditorView, place: Place) => boolean) => InsertProblem | null;
}

let opened = 0;

/** Where `pos` is on the screen; the top of the editor for one not drawn. */
function lineOnScreen(view: EditorView, pos: number): LineOnScreen {
  const { left, top, bottom } = view.coordsAtPos(pos) ?? view.dom.getBoundingClientRect();
  return { left, top, bottom };
}

/** A panel beside the text in which one kind of thing is written for the note. */
export function insertPanelStore<Start>(): InsertPanelStore<Start> {
  const useStore = create<PanelState<Start>>(() => ({ open: null }));
  const place = notePlace();
  const close = (): void => {
    const { open } = useStore.getState();
    if (!open) return;
    useStore.setState({ open: null });
    place.set(open.view, null);
    typeAtCaret(open.view);
  };
  const closedWithEditor = ViewPlugin.define((view) => ({
    destroy() {
      if (useStore.getState().open?.view === view) useStore.setState({ open: null });
    },
  }));
  return {
    useStore,
    extension: [place.field, closedWithEditor],
    show(view, start, { from, to }, isChange) {
      place.set(view, { from, to });
      opened += 1;
      useStore.setState({ open: { id: opened, view, start, isChange, over: view.state.sliceDoc(from, to), line: { ...lineOnScreen(view, from), bottom: lineOnScreen(view, to).bottom } } });
    },
    close,
    insert(put) {
      const { open } = useStore.getState();
      const at = open && place.in(open.view);
      if (!open || !at || open.view.state.sliceDoc(at.from, at.to) !== open.over) return "changed";
      if (!put(open.view, at)) return "place";
      close();
      return null;
    },
  };
}
