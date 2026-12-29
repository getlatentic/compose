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

const CLOSER = /^[\s>]*(?:`{3,}|~{3,})[ \t]*$/;
/** The parser counts from behind the mark some programs start a file with. */
const marksBefore = (markdown: string): number => (markdown.startsWith("\ufeff") ? 1 : 0);

/** The fences of a note that stand on lines of their own and are closed, as
 *  the editor finds them: at the top, or in a list item or a quote. */
export function fencesDrawn(markdown: string): DrawnFence[] {
  const fences: DrawnFence[] = [];
  const shift = marksBefore(markdown);
  const visit = (node: Node): void => {
    if (node.type === "blockquote" || node.type === "list" || node.type === "listItem") node.children.forEach(visit);
    if (node.type !== "code" || node.position?.start.offset === undefined || node.position.end.offset === undefined) return;
    const start = node.position.start.offset + shift;
    const end = node.position.end.offset + shift;
    const prefix = markdown.slice(start - (node.position.start.column - 1), start);
    const lastLine = markdown.slice(markdown.lastIndexOf("\n", end - 1) + 1, end);
    const isClosed = node.position.end.line > node.position.start.line && CLOSER.test(lastLine);
    if (/[^\s>]/.test(prefix) || !isClosed) return;
    fences.push({ info: [node.lang, node.meta].filter(Boolean).join(" "), source: node.value, prefix, start, end });
  };
  parser.parse(markdown).children.forEach(visit);
  return fences;
}
