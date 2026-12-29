import { StateEffect, StateField, type Extension } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";

export interface Place {
  readonly from: number;
  readonly to: number;
}

/** Where in a note the thing written in an open panel goes. */
export interface NotePlace {
  readonly field: Extension;
  readonly in: (view: EditorView) => Place | null;
  readonly set: (view: EditorView, place: Place | null) => void;
}

/** A place that moves with the text, which the assistant or another window can
 *  change while the panel is open. */
export function notePlace(): NotePlace {
  const placed = StateEffect.define<Place | null>();
  const field = StateField.define<Place | null>({
    create: () => null,
    update(place, tr) {
      for (const effect of tr.effects) if (effect.is(placed)) return effect.value;
      if (!place || !tr.docChanged) return place;
      const from = tr.changes.mapPos(place.from, 1);
      return { from, to: Math.max(from, tr.changes.mapPos(place.to, -1)) };
    },
  });
  return {
    field,
    in: (view) => view.state.field(field, false) ?? null,
    set: (view, place) => view.dispatch({ effects: placed.of(place) }),
  };
}
