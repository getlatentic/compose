import { isMermaidFenceInfo, renderMermaidToSvg } from "@latentic/live-markdown";

import { fencesDrawn } from "../markdown/fencesDrawn";

/**
 * Pre-render the document's mermaid diagrams to SVG for export.
 *
 * There is no Rust mermaid renderer, so the export backend can't turn a
 * ```mermaid fence into a diagram on its own. We render each fence here — with
 * the same `mermaid` the editor uses, so an already-shown diagram is a cache
 * hit — and hand the backend a `{ trimmed-source → svg }` map it inlines. A
 * fence that fails to render is simply absent from the map; the backend then
 * degrades it to its source, never a blank.
 *
 * Fences are discovered by PARSING the markdown (`fencesDrawn`), not by scanning lines — so closer length, indentation, and
 * nesting follow the same CommonMark grammar the export's comrak side uses,
 * and the `{source → svg}` keys can't diverge from what the backend looks up.
 */
export async function collectMermaidSvgs(markdown: string): Promise<Record<string, string>> {
  const sources = extractMermaidSources(markdown);
  // Built as a Map: bracket-assignment onto a plain object silently drops a
  // key like "__proto__" (it hits the prototype setter), and a diagram whose
  // source is exactly that would vanish from the export map.
  const svgs = new Map<string, string>();
  await Promise.all(
    sources.map(async (source) => {
      const result = await renderMermaidToSvg(source);
      if (result.ok) {
        svgs.set(source, result.svg);
      }
    }),
  );
  return Object.fromEntries(svgs);
}

/** The trimmed sources of the note's diagrams, each once: the fences the
 *  editor draws, with a bare `mermaid` tag. */
function extractMermaidSources(markdown: string): string[] {
  const diagrams = fencesDrawn(markdown).filter(({ info }) => isMermaidFenceInfo(info));
  return [...new Set(diagrams.map(({ source }) => source.trim()))];
}
