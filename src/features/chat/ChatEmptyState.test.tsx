import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { ChatEmptyState } from "./ChatEmptyState";

const NOTES = { label: "Q3 field notes.md", path: "Q3 field notes.md", workspaceId: "a" };
const openIn = (path: string, workspaceId = "a") => ({ path, workspaceId });

describe("ChatEmptyState", () => {
  it("names the context file and offers file-specific prompts", () => {
    const html = renderToStaticMarkup(
      <ChatEmptyState contextFile={NOTES} folderNames={["a"]} openFile={openIn("Q3 field notes.md")} onUseSuggestion={() => {}} />,
    );
    expect(html).toContain("Ask the assistant");
    expect(html).toContain("Q3 field notes.md");
    expect(html).toContain("the file you"); // "the file you're viewing"
    expect(html).toContain("Summarize this file");
  });

  it("says so when the open file is not the one in context", () => {
    const html = renderToStaticMarkup(
      <ChatEmptyState contextFile={NOTES} folderNames={["a"]} openFile={openIn("Work/Alpha.md")} onUseSuggestion={() => {}} />,
    );
    expect(html).toContain("<strong>Q3 field notes.md</strong>, not the file you");
    expect(html).toContain("Add this file");
    expect(html).toContain("Summarize Q3 field notes.md");
    expect(html).not.toContain("Summarize this file");
  });

  it("does not speak of an open file when none is open", () => {
    const html = renderToStaticMarkup(
      <ChatEmptyState contextFile={NOTES} folderNames={["a"]} openFile={null} onUseSuggestion={() => {}} />,
    );
    expect(html).toContain("I can already see <strong>Q3 field notes.md</strong>.");
    expect(html).not.toContain("the file you");
  });

  it("falls back to workspace prompts when no file is in context", () => {
    const html = renderToStaticMarkup(
      <ChatEmptyState contextFile={null} folderNames={["a"]} openFile={openIn("Alpha.md")} onUseSuggestion={() => {}} />,
    );
    expect(html).toContain("Ask the assistant");
    expect(html).not.toContain("the file you"); // the file line is omitted
    expect(html).toContain("What can you help me do?");
  });

  it("does not take the note of that name in another folder for the one in context", () => {
    const html = renderToStaticMarkup(
      <ChatEmptyState contextFile={NOTES} folderNames={["a", "b"]} openFile={openIn(NOTES.path, "b")} onUseSuggestion={() => {}} />,
    );
    expect(html).toContain("Add this file");
  });

  it("names the folders it can work in where there are several", () => {
    const html = renderToStaticMarkup(
      <ChatEmptyState contextFile={null} folderNames={["Thesis", "Reading notes", "Journal"]} openFile={null} onUseSuggestion={() => {}} />,
    );
    expect(html).toContain("organize the notes in Thesis, Reading notes and Journal.");
  });
});
