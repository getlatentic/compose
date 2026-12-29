import { describe, expect, it } from "vitest";

import { formsAsMarkdown } from "./formsAsMarkdown";
import { markdownToClipboardHtml } from "./markdownToClipboardHtml";

const FORM = "```form\nName: Ada *L*\nWhy? (long answer):\n    # One\n\n    Two\nSize (one of S, M):\n[x] Agreed\n```";

describe("a form for a reader who cannot fill it in", () => {
  it("is its questions and answers, as they were typed", () => {
    expect(markdownToClipboardHtml(`Intro\n\n${FORM}\n\nEnd`)).toBe(
      [
        "<p>Intro</p>",
        "<p><strong>Name</strong><br>\nAda *L*</p>",
        "<p><strong>Why?</strong><br>\n# One<br>\n&nbsp;<br>\nTwo</p>",
        "<p><strong>Size</strong></p>",
        "<p>☑ Agreed</p>",
        "<p>End</p>",
      ].join("\n").replace("&nbsp;", "\u00a0"),
    );
  });

  it("stays in its list item or quote", () => {
    expect(formsAsMarkdown("- a\n\n  ```form\n  B: c\n  D: e\n  ```\n- f")).toBe("- a\n\n  **B**\\\n  c\n\n  **D**\\\n  e\n- f");
    expect(formsAsMarkdown("> ```form\n> B: c\n> D:\n> ```")).toBe("> **B**\\\n> c\n>\n> **D**");
  });

  it("leaves everything else as it is", () => {
    const note = "The form below.\n\n```js\nform\n```\n\n````md\n" + FORM + "\n````\n";
    expect(formsAsMarkdown(note)).toBe(note);
  });
});
