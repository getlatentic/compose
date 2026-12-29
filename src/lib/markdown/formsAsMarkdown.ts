import { type Question, readForm } from "@latentic/live-markdown";

import { fencesDrawn } from "./fencesDrawn";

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
  for (const { info, source, prefix, start, end } of fencesDrawn(markdown)) {
    if (!/^form$/i.test(info)) continue;
    const written = readForm(source).map(({ question }) => questionAsMarkdown(question)).join("\n\n");
    pieces.push(markdown.slice(copied, start), written.split("\n").map((line, at) => (at === 0 ? line : (prefix + line).trimEnd())).join("\n"));
    copied = end;
  }
  return pieces.join("") + markdown.slice(copied);
}
