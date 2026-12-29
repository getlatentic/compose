import { memo, useCallback, useState, type MouseEvent } from "react";

import { Typeset } from "./FormulaPreview";
import { SYMBOL_GROUPS, type FormulaSymbol, type SymbolGroup } from "./formulaSymbols";

interface SymbolPaletteProps {
  /** The group shown first. */
  readonly start: string;
  readonly onPick: (symbol: FormulaSymbol) => void;
}

// A press leaves the caret in the field the symbol goes in.
const keepCaret = (event: MouseEvent): void => event.preventDefault();

export const SymbolPalette = memo(function SymbolPalette({ start, onPick }: SymbolPaletteProps) {
  const [key, setKey] = useState(start);
  const shown = SYMBOL_GROUPS.find((group) => group.key === key) ?? SYMBOL_GROUPS[0];
  return (
    <section className="symbol-palette" aria-label="Symbols" onMouseDown={keepCaret}>
      <nav className="symbol-palette__groups" aria-label="Kinds of symbol">
        {SYMBOL_GROUPS.map((group) => (
          <GroupButton key={group.key} group={group} isShown={group === shown} onShow={setKey} />
        ))}
      </nav>
      <ul className={`symbol-palette__symbols${shown.key === "matrices" ? " symbol-palette__symbols--large" : ""}`}>
        {shown.symbols.map((symbol) => (
          <li key={symbol.name}>
            <SymbolButton symbol={symbol} onPick={onPick} />
          </li>
        ))}
      </ul>
    </section>
  );
});

function GroupButton({ group, isShown, onShow }: { readonly group: SymbolGroup; readonly isShown: boolean; readonly onShow: (key: string) => void }) {
  const show = useCallback(() => onShow(group.key), [group.key, onShow]);
  return (
    <button type="button" className="symbol-palette__group" aria-pressed={isShown} onClick={show}>
      {group.label}
    </button>
  );
}

function SymbolButton({ symbol, onPick }: { readonly symbol: FormulaSymbol; readonly onPick: (symbol: FormulaSymbol) => void }) {
  const pick = useCallback(() => onPick(symbol), [onPick, symbol]);
  return (
    <button type="button" className="symbol-palette__symbol" aria-label={symbol.name} title={symbol.name} onClick={pick}>
      <Typeset tex={symbol.shown} />
    </button>
  );
}
