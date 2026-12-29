import type { EditorView } from "@codemirror/view";
import { formulaToPut, putFormula, type Formula, type FormulaText } from "@latentic/live-markdown";

import { insertPanelStore, type InsertProblem, type OpenInsertPanel } from "./insertPanelStore";

export type FormulaPanelKind = "formula" | "symbol";

interface FormulaStart extends FormulaText {
  readonly kind: FormulaPanelKind;
}

export type OpenFormulaPanel = OpenInsertPanel<FormulaStart>;

const panel = insertPanelStore<FormulaStart>();

export const useFormulaPanelStore = panel.useStore;
export const formulaPanelExtension = panel.extension;
export const closeFormulaPanel = panel.close;

const show = (view: EditorView, kind: FormulaPanelKind, formula: Formula, isChange: boolean): void =>
  panel.show(view, { kind, tex: formula.tex, ownLine: formula.ownLine }, formula, isChange);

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

/** Puts the formula in the note, or says why it can not go there. */
export const insertFormula = (text: FormulaText): InsertProblem | null => panel.insert((view, place) => putFormula(view, text, place));
