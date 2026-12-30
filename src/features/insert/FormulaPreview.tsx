import { renderMathInto } from "@latentic/live-markdown";
import { useEffect, useRef } from "react";

/** The formula as the note will show it. */
export function FormulaPreview({ tex, ownLine }: { readonly tex: string; readonly ownLine: boolean }) {
  const isEmpty = tex.trim() === "";
  return (
    <output className="insert-panel__preview insert-panel__preview--centred" aria-label="Preview">
      {isEmpty ? <span className="insert-panel__empty">Your formula shows here</span> : <Typeset tex={tex} ownLine={ownLine} />}
    </output>
  );
}

/** LaTeX, drawn. */
export function Typeset({ tex, ownLine = false }: { readonly tex: string; readonly ownLine?: boolean }) {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (ref.current) void renderMathInto(ref.current, tex, ownLine);
  }, [tex, ownLine]);
  return <span ref={ref} />;
}
