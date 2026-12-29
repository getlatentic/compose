import { type Question, readForm } from "@latentic/live-markdown";
import remarkParse from "remark-parse";
import { unified } from "unified";

const parser = unified().use(remarkParse);

/** `text` with every sign written so that Markdown leaves it as it is. */
const plain = (text: string): string => text.trim().replace(/[!-/:-@[-`{-~]/g, "\\$&");

function questionAsMarkdown({ kind, label, answer }: Question): string {
  if (kind === "text") return plain(label);
  if (kind === "tick box") return `${answer === "" ? "☐" : "☑"} ${plain(label)}`;
  // An empty line would end the paragraph, and a line break keeps it one answer.
  const lines = answer.split("\n").map((line) => plain(line) || "&nbsp;");
  return [`**${plain(label) || "&nbsp;"}**`, ...(answer.trim() === "" ? [] : lines)].join("\\\n");
}

/**
 * The note with each form written as its questions and answers, for a reader
 * who has no form to fill in: an export, a print, a paste into another app.
 */
export function formsAsMarkdown(markdown: string): string {
  if (!/form/i.test(markdown)) return markdown;
  const pieces: string[] = [];
  let copied = 0;
  for (const node of parser.parse(markdown).children) {
    const { start, end } = node.position ?? {};
    if (node.type !== "code" || start?.offset === undefined || end?.offset === undefined) continue;
    if (!/^form$/i.test(node.lang ?? "") || node.meta || start.column !== 1) continue;
    pieces.push(markdown.slice(copied, start.offset), readForm(node.value).map(({ question }) => questionAsMarkdown(question)).join("\n\n"));
    copied = end.offset;
  }
  return pieces.join("") + markdown.slice(copied);
}
