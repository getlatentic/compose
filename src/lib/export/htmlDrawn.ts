import { sanitizedHtml } from "@latentic/live-markdown";
import remarkParse from "remark-parse";
import { unified } from "unified";

const parser = unified().use(remarkParse);

type Node = ReturnType<typeof parser.parse>["children"][number] | ReturnType<typeof parser.parse>;

/** What the backend looks HTML up by, the same as `html_drawn.rs`. The spaces in
 *  front of its lines are kept: in `<pre>` they are seen. */
const keyOf = (html: string): string => html.replace(/\r\n?/g, "\n").replace(/^[ \t\n]+|[ \t\n]+$/g, "");

/** Whether `html` starts with a tag that is not one, such as `<your name>`:
 *  words of the user's, to be seen. */
function isPlaceholder(html: string): boolean {
  const name = /^<\/?([a-z][^\s/>]*)/i.exec(html)?.[1];
  return name !== undefined && (/[^a-z0-9]/i.test(name) || document.createElement(name) instanceof HTMLUnknownElement);
}

function asText(html: string): string {
  const text = document.createElement("div");
  text.textContent = html;
  return text.innerHTML;
}

/** `html` with nothing that runs, and with each part that opens on a click
 *  open: paper has no click. */
function forPaper(html: string): string {
  const page = document.createElement("template");
  page.innerHTML = sanitizedHtml(html);
  for (const details of page.content.querySelectorAll("details")) details.open = true;
  return page.innerHTML;
}

/** Tags in the text that show something with nothing between them. */
const SHOWN_IN_TEXT = /^<(?:br|img)\b/i;

/** HTML of the text. A tag that only styles the words beside it is left out. */
function inText(html: string): string | null {
  if (isPlaceholder(html)) return asText(html);
  return SHOWN_IN_TEXT.test(html) ? forPaper(html) : null;
}

/** HTML on lines of its own. What shows nothing is a comment or a tag left
 *  open, but for a placeholder. */
function onLines(html: string): string {
  const drawn = forPaper(html);
  return drawn.trim() === "" && isPlaceholder(html) ? `<p>${asText(html)}</p>` : drawn;
}

/** The HTML of a note as it goes in an export, by its source. The backend has
 *  nothing to clean HTML with, so it puts in only what is given here. */
export function collectHtmlDrawn(markdown: string): Record<string, string> {
  const drawn = new Map<string, string>();
  const visit = (node: Node, isInText: boolean): void => {
    const html = node.type === "html" ? (isInText ? inText : onLines)(node.value) : null;
    if (node.type === "html" && html !== null) drawn.set(keyOf(node.value), html);
    if (!("children" in node)) return;
    const holdsBlocks = ["root", "blockquote", "list", "listItem"].includes(node.type);
    for (const child of node.children) visit(child as Node, !holdsBlocks);
  };
  visit(parser.parse(markdown), false);
  return Object.fromEntries(drawn);
}
