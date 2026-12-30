import { htmlProblem, type HtmlProblem } from "@latentic/live-markdown";
import { useCallback, useState, type ChangeEvent, type FormEvent, type KeyboardEvent } from "react";

import { closeHtmlPanel, insertHtml, type OpenHtmlPanel } from "./htmlPanelStore";
import { NOTE_CHANGED } from "./insertMessages";
import type { InsertProblem } from "./insertPanelStore";

const HINT = "Scripts are left out, to keep the note safe.";
const PROBLEMS: Record<HtmlProblem, string> = {
  empty: "Nothing in this HTML would show.",
  unclosed: "One of the tags isn’t closed yet.",
  long: "This HTML is too long to show in a note.",
};
const REFUSALS: Record<InsertProblem, string> = {
  changed: NOTE_CHANGED,
  place: "This HTML can’t go there. Try an empty line.",
};

/** What is typed in the HTML panel, and what its keys and buttons do. */
export function useHtmlForm({ start }: OpenHtmlPanel) {
  const [html, setHtml] = useState(start.html);
  const [refused, setRefused] = useState<InsertProblem | null>(null);
  const problem = htmlProblem(html);

  const typed = useCallback((event: ChangeEvent<HTMLTextAreaElement>) => {
    setHtml(event.target.value);
    setRefused(null);
  }, []);
  const submit = useCallback(
    (event: FormEvent) => {
      event.preventDefault();
      setRefused(insertHtml(html));
    },
    [html],
  );
  const pressed = useCallback((event: KeyboardEvent<HTMLFormElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeHtmlPanel();
    }
    if (event.key !== "Enter" || !event.metaKey || event.nativeEvent.isComposing) return;
    event.preventDefault();
    event.currentTarget.requestSubmit();
  }, []);

  const isBlank = html.trim() === "";
  const status = refused ? REFUSALS[refused] : problem && !isBlank ? PROBLEMS[problem] : HINT;
  return { html, canPut: problem === null, status, typed, submit, pressed };
}
