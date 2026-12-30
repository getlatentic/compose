import { useCallback, useLayoutEffect, useRef, useState, type ChangeEvent, type FormEvent, type KeyboardEvent } from "react";

import type { SegmentOption } from "../shared/SegmentedControl";
import { closeFormulaPanel, insertFormula, type OpenFormulaPanel } from "./formulaPanelStore";
import { NOTE_CHANGED } from "./insertMessages";
import { withSymbol, type FormulaSymbol } from "./formulaSymbols";

type Place = "line" | "text";

export const PLACES: readonly SegmentOption<Place>[] = [
  { value: "line", label: "On its own line" },
  { value: "text", label: "In the text" },
];

const CANNOT_GO_THERE = "This formula can’t go there. Check it for a $ sign, or try the other place.";

/** What is typed in the formula panel, and what its keys and buttons do. */
export function useFormulaForm({ start, isChange }: OpenFormulaPanel) {
  const [tex, setTex] = useState(start.tex);
  const [place, choosePlace] = useState<Place>(start.ownLine ? "line" : "text");
  const [problem, setProblem] = useState<string | null>(null);
  const fieldRef = useRef<HTMLTextAreaElement>(null);
  const caret = useRef<number | null>(start.tex.length);

  // React puts the caret at the end of a value it sets.
  useLayoutEffect(() => {
    if (caret.current === null) return;
    fieldRef.current?.setSelectionRange(caret.current, caret.current);
    caret.current = null;
  }, [tex]);

  const typed = useCallback((event: ChangeEvent<HTMLTextAreaElement>) => {
    setTex(event.target.value);
    setProblem(null);
  }, []);
  const setPlace = useCallback((next: Place) => {
    choosePlace(next);
    setProblem(null);
  }, []);
  const addSymbol = useCallback((symbol: FormulaSymbol) => {
    const field = fieldRef.current;
    if (!field) return;
    const next = withSymbol({ text: field.value, from: field.selectionStart, to: field.selectionEnd }, symbol.typed);
    caret.current = next.from;
    setTex(next.text);
    setProblem(null);
    field.focus();
  }, []);
  const submit = useCallback(
    (event: FormEvent) => {
      event.preventDefault();
      const refused = insertFormula({ tex, ownLine: place === "line" });
      if (refused) setProblem(refused === "changed" ? NOTE_CHANGED : CANNOT_GO_THERE);
    },
    [place, tex],
  );
  const pressed = useCallback(
    (event: KeyboardEvent<HTMLFormElement>) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        closeFormulaPanel();
      }
      // A formula on its own line can have lines of its own.
      const isInField = event.target === fieldRef.current;
      const puts = event.key === "Enter" && !event.nativeEvent.isComposing && isInField && (event.metaKey || (place === "text" && !event.shiftKey));
      if (!puts) return;
      event.preventDefault();
      event.currentTarget.requestSubmit();
    },
    [place],
  );

  const title = start.kind === "symbol" ? "Symbol" : "Formula";
  const hint = `Written in LaTeX. ${place === "line" ? "⌘Return" : "Return"} to ${isChange ? "update" : "insert"}.`;
  return { title, hint, tex, place, problem, fieldRef, typed, setPlace, addSymbol, submit, pressed };
}
