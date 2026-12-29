import type { EditorView } from "@codemirror/view";
import { drawHtml } from "@latentic/live-markdown";
import { useEffect, useRef, type MouseEvent } from "react";

interface HtmlPreviewProps {
  readonly html: string;
  /** The note it is for, whose pictures it can show. */
  readonly view: EditorView;
}

/** A link would take the app's own page away. */
function stayHere(event: MouseEvent): void {
  if (event.target instanceof Element && event.target.closest("a")) event.preventDefault();
}

/** The HTML as the note will show it, in the note's own styles. */
export function HtmlPreview({ html, view }: HtmlPreviewProps) {
  const isEmpty = html.trim() === "";
  return (
    <output className="insert-panel__preview html-preview" aria-label="Preview" onClick={stayHere}>
      {isEmpty ? <span className="insert-panel__empty">Your HTML shows here</span> : <Drawn html={html} view={view} />}
    </output>
  );
}

function Drawn({ html, view }: HtmlPreviewProps) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (ref.current) drawHtml(ref.current, html, view.state);
  }, [html, view]);
  return (
    <div className={view.themeClasses}>
      <div ref={ref} className="cm-html-block" />
    </div>
  );
}
