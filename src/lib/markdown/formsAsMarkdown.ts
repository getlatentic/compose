import { type Question, readForm } from "@latentic/live-markdown";

import { fencesDrawn } from "./fencesDrawn";

/** Spaces that a reader would not see: those in front, and all but one between words. */
const HIDDEN_SPACES = /^[ \t]+| +(?= )/g;
const asShown = (spaces: string): string => spaces.replace(/\t/g, "    ").replace(/ /g, "&nbsp;");

/** `text` with every sign written so that Markdown leaves it as it is. */
const plain = (text: string): string => text.trimEnd().replace(/[!-/:-@[-`{-~]/g, "\\$&").replace(HIDDEN_SPACES, asShown);

function questionAsMarkdown({ kind, label, answer }: Question): string {
  if (kind === "text") return plain(label);
  if (kind === "tick box") return `${answer === "" ? "☐" : "☑"} ${plain(label)}`;
  // An empty line would end the paragraph, and a line break keeps it one answer.
  const lines = answer.split("\n").map((line) => plain(line) || "&nbsp;");
  return [`**${plain(label) || "&nbsp;"}**`, ...(answer.trim() === "" ? [] : lines)].join("\\\n");
}

const hasText = (line: string): boolean => /[^\s>]/.test(line);

function hasTextBefore(markdown: string, start: number): boolean {
  const end = markdown.lastIndexOf("\n", start - 1);
  return start > 0 && end > 0 && hasText(markdown.slice(markdown.lastIndexOf("\n", end - 1) + 1, end));
}

function hasTextAfter(markdown: string, end: number): boolean {
  const from = markdown.indexOf("\n", end) + 1;
  const to = markdown.indexOf("\n", from);
  return from > 0 && hasText(markdown.slice(from, to === -1 ? undefined : to));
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
    const questions = readForm(source.replace(/\r\n?/g, "\n")).map(({ question }) => questionAsMarkdown(question));
    const lines = questions.join("\n\n").split("\n");
    // What stands right beside a form would be read as one paragraph with it.
    if (hasTextBefore(markdown, start)) lines.unshift("");
    if (hasTextAfter(markdown, end)) lines.push("");
    pieces.push(markdown.slice(copied, start), lines.map((line, at) => (at === 0 ? line : (prefix + line).trimEnd())).join("\n"));
    copied = end;
  }
  return pieces.join("") + markdown.slice(copied);
}
