import { createPortal } from "react-dom";

import { SegmentedControl } from "../shared/SegmentedControl";
import { FormulaPreview } from "./FormulaPreview";
import { closeFormulaPanel, useFormulaPanelStore, type OpenFormulaPanel } from "./formulaPanelStore";
import { INSERT_PANEL_TITLE, InsertPanel } from "./InsertPanel";
import { SymbolPalette } from "./SymbolPalette";
import { PLACES, useFormulaForm } from "./useFormulaForm";

/** Where a formula is written, with no `$` to type. */
export function FormulaPanel() {
  const open = useFormulaPanelStore((state) => state.open);
  return open ? createPortal(<FormulaForm key={open.id} panel={open} />, document.body) : null;
}

function FormulaForm({ panel }: { readonly panel: OpenFormulaPanel }) {
  const form = useFormulaForm(panel);
  return (
    <InsertPanel
      title={form.title}
      className="formula-panel"
      line={panel.line}
      choices={<SegmentedControl name="formula-place" labelledBy={INSERT_PANEL_TITLE} options={PLACES} value={form.place} onChange={form.setPlace} />}
      status={form.problem ?? form.hint}
      isChange={panel.isChange}
      canPut={form.tex.trim() !== ""}
      onSubmit={form.submit}
      onKeyDown={form.pressed}
      onClose={closeFormulaPanel}
    >
      <FormulaPreview tex={form.tex} ownLine={form.place === "line"} />
      <textarea
        ref={form.fieldRef}
        className="insert-panel__source"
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
      <SymbolPalette start={panel.start.kind === "symbol" ? "greek" : "common"} onPick={form.addSymbol} />
    </InsertPanel>
  );
}
