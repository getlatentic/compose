import remarkParse from "remark-parse";
import { unified } from "unified";

const parser = unified().use(remarkParse);

/** A fence that the editor can draw as a block. */
export interface DrawnFence {
  readonly info: string;
  readonly source: string;
  /** What each of its lines has in front, in a list item or a quote. */
  readonly prefix: string;
  readonly start: number;
  readonly end: number;
}

type Node = ReturnType<typeof parser.parse>["children"][number];

/** The fences of a note that stand on lines of their own and are closed, as
 *  the editor finds them: at the top, or in a list item or a quote. */
export function fencesDrawn(markdown: string): DrawnFence[] {
  const fences: DrawnFence[] = [];
  const visit = (node: Node): void => {
    if (node.type === "blockquote" || node.type === "list" || node.type === "listItem") node.children.forEach(visit);
    if (node.type !== "code" || node.position?.start.offset === undefined || node.position.end.offset === undefined) return;
    const { start, end } = node.position;
    const prefix = markdown.slice(node.position.start.offset - (start.column - 1), node.position.start.offset);
    const lines = node.value === "" ? 0 : node.value.split("\n").length;
    // One with no closing line ends on its last line of text.
    if (/[^\s>]/.test(prefix) || end.line - start.line + 1 < lines + 2) return;
    fences.push({ info: [node.lang, node.meta].filter(Boolean).join(" "), source: node.value, prefix, start: node.position.start.offset, end: node.position.end.offset });
  };
  parser.parse(markdown).children.forEach(visit);
  return fences;
}
