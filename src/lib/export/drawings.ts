import { collectHtmlDrawn } from "./htmlDrawn";
import { collectMermaidSvgs } from "./mermaidSvgs";

/** The parts of a note that only the page can draw, by their source. */
export interface Drawings {
  readonly mermaidSvgs: Record<string, string>;
  readonly html: Record<string, string>;
}

export async function collectDrawings(markdown: string): Promise<Drawings> {
  return { mermaidSvgs: await collectMermaidSvgs(markdown), html: collectHtmlDrawn(markdown) };
}
