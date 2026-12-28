import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { ChatEmptyState } from "./ChatEmptyState";

const NOTES = { label: "Q3 field notes.md", path: "Q3 field notes.md" };

describe("ChatEmptyState", () => {
  it("names the context file and offers file-specific prompts", () => {
    const html = renderToStaticMarkup(
      <ChatEmptyState contextFile={NOTES} openFilePath="Q3 field notes.md" onUseSuggestion={() => {}} />,
    );
    expect(html).toContain("Ask the assistant");
    expect(html).toContain("Q3 field notes.md");
    expect(html).toContain("the file you"); // "the file you're viewing"
    expect(html).toContain("Summarize this file");
  });

  it("says so when the open file is not the one in context", () => {
    const html = renderToStaticMarkup(
      <ChatEmptyState contextFile={NOTES} openFilePath="Work/Alpha.md" onUseSuggestion={() => {}} />,
    );
    expect(html).toContain("<strong>Q3 field notes.md</strong>, not the file you");
    expect(html).toContain("Add this file");
    expect(html).toContain("Summarize Q3 field notes.md");
    expect(html).not.toContain("Summarize this file");
  });

  it("does not speak of an open file when none is open", () => {
    const html = renderToStaticMarkup(
      <ChatEmptyState contextFile={NOTES} openFilePath="" onUseSuggestion={() => {}} />,
    );
    expect(html).toContain("I can already see <strong>Q3 field notes.md</strong>.");
    expect(html).not.toContain("the file you");
  });

  it("falls back to workspace prompts when no file is in context", () => {
    const html = renderToStaticMarkup(
      <ChatEmptyState contextFile={null} openFilePath="Alpha.md" onUseSuggestion={() => {}} />,
    );
    expect(html).toContain("Ask the assistant");
    expect(html).not.toContain("the file you"); // the file line is omitted
    expect(html).toContain("What can you help me do?");
  });
});
