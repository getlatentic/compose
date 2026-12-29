import { ViewPlugin, type EditorView } from "@codemirror/view";
import { formulaToPut, putFormula, typeAtCaret, type Formula, type FormulaText } from "@latentic/live-markdown";
import { create } from "zustand";

import { formulaPlace, placeOfFormula } from "./formulaPlace";
import type { LineOnScreen } from "./placeByLine";

export type FormulaPanelKind = "formula" | "symbol";

export interface OpenFormulaPanel {
  /** One for each time the panel opens. */
  readonly id: number;
  readonly view: EditorView;
  readonly kind: FormulaPanelKind;
  /** What the panel starts with. */
  readonly start: FormulaText;
  /** Where on the screen the formula goes. */
  readonly line: LineOnScreen;
  /** A formula of the note is being changed, not a new one written. */
  readonly isChange: boolean;
}

interface FormulaPanelState {
  readonly open: OpenFormulaPanel | null;
}

export const useFormulaPanelStore = create<FormulaPanelState>(() => ({ open: null }));

let opened = 0;

/** Where `pos` is on the screen; the top of the editor for one not drawn. */
function lineOnScreen(view: EditorView, pos: number): LineOnScreen {
  const { left, top, bottom } = view.coordsAtPos(pos) ?? view.dom.getBoundingClientRect();
  return { left, top, bottom };
}

function show(view: EditorView, kind: FormulaPanelKind, formula: Formula, isChange: boolean): void {
  view.dispatch({ effects: placeOfFormula.of({ from: formula.from, to: formula.to }) });
  opened += 1;
  useFormulaPanelStore.setState({
    open: { id: opened, view, kind, isChange, start: { tex: formula.tex, ownLine: formula.ownLine }, line: { ...lineOnScreen(view, formula.from), bottom: lineOnScreen(view, formula.to).bottom } },
  });
}

/** Opens the panel for a new formula, for the words selected, or for the
 *  formula selected. On an empty line a formula gets that line to itself. */
export function openFormulaPanel(view: EditorView, kind: FormulaPanelKind): void {
  const { state } = view;
  const formula = formulaToPut(state);
  const isChange = formula.to > formula.from && state.sliceDoc(formula.from, formula.to).startsWith("$");
  const isLineEmpty = state.doc.lineAt(formula.from).text.trim() === "";
  show(view, kind, isChange ? formula : { ...formula, ownLine: kind === "formula" && isLineEmpty }, isChange);
}

/** Opens the panel to change `formula`. */
export const changeFormula = (view: EditorView, formula: Formula): void => show(view, "formula", formula, true);

export function closeFormulaPanel(): void {
  const { open } = useFormulaPanelStore.getState();
  if (!open) return;
  useFormulaPanelStore.setState({ open: null });
  open.view.dispatch({ effects: placeOfFormula.of(null) });
  typeAtCaret(open.view);
}

/** Puts the formula in the note and closes the panel. False, with the panel
 *  still open, where it can not go. */
export function insertFormula(text: FormulaText): boolean {
  const { open } = useFormulaPanelStore.getState();
  const place = open?.view.state.field(formulaPlace, false);
  if (!open || !place || !putFormula(open.view, text, place)) return false;
  closeFormulaPanel();
  return true;
}

/** Closes the panel when the note it writes in is closed. */
export const closedWithEditor = ViewPlugin.define((view) => ({
  destroy() {
    if (useFormulaPanelStore.getState().open?.view === view) useFormulaPanelStore.setState({ open: null });
  },
}));
