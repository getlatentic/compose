import { StateEffect, StateField } from "@codemirror/state";

interface Place {
  readonly from: number;
  readonly to: number;
}

export const placeOfFormula = StateEffect.define<Place | null>();

/** Where the formula of the open panel goes. It moves with the text, which the
 *  assistant or another window can change while the panel is open. */
export const formulaPlace = StateField.define<Place | null>({
  create: () => null,
  update(place, tr) {
    for (const effect of tr.effects) if (effect.is(placeOfFormula)) return effect.value;
    if (!place || !tr.docChanged) return place;
    const from = tr.changes.mapPos(place.from, 1);
    return { from, to: Math.max(from, tr.changes.mapPos(place.to, -1)) };
  },
});
