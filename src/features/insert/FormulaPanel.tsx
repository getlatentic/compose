import { X } from "lucide-react";
import { createPortal } from "react-dom";

import { SegmentedControl } from "../shared/SegmentedControl";
import { FormulaPreview } from "./FormulaPreview";
import { closeFormulaPanel, useFormulaPanelStore, type OpenFormulaPanel } from "./formulaPanelStore";
import { SymbolPalette } from "./SymbolPalette";
import { PLACES, useFormulaForm } from "./useFormulaForm";
import { usePlaceByLine } from "./usePlaceByLine";

/** Where a formula is written, with no `$` to type. */
export function FormulaPanel() {
  const open = useFormulaPanelStore((state) => state.open);
  return open ? createPortal(<FormulaForm key={open.id} panel={open} />, document.body) : null;
}

function FormulaForm({ panel }: { readonly panel: OpenFormulaPanel }) {
  const form = useFormulaForm(panel);
  const ref = usePlaceByLine<HTMLFormElement>(panel.line);
  return (
    <form ref={ref} className="formula-panel" role="dialog" aria-labelledby="formula-panel-title" onSubmit={form.submit} onKeyDown={form.pressed}>
      <header className="formula-panel__header">
        <h2 id="formula-panel-title">{form.title}</h2>
        <SegmentedControl name="formula-place" labelledBy="formula-panel-title" options={PLACES} value={form.place} onChange={form.setPlace} />
        <button type="button" className="formula-panel__close" aria-label="Close" onClick={closeFormulaPanel}>
          <X size={16} strokeWidth={1.75} aria-hidden />
        </button>
      </header>
      <FormulaPreview tex={form.tex} ownLine={form.place === "line"} />
      <textarea
        ref={form.fieldRef}
        className="formula-panel__source"
        aria-label="Formula in LaTeX"
        placeholder="\frac{a}{b}"
        rows={2}
        value={form.tex}
        onChange={form.typed}
        autoFocus
        autoCapitalize="off"
        autoCorrect="off"
        spellCheck={false}
      />
      <SymbolPalette start={panel.kind === "symbol" ? "greek" : "common"} onPick={form.addSymbol} />
      <footer className="formula-panel__footer">
        <p role="status">{form.problem ?? form.hint}</p>
        <button type="button" className="formula-panel__button" onClick={closeFormulaPanel}>
          Cancel
        </button>
        <button type="submit" className="formula-panel__button formula-panel__button--main" disabled={form.tex.trim() === ""}>
          {panel.isChange ? "Update" : "Insert"}
        </button>
      </footer>
    </form>
  );
}
