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
    expect(formsAsMarkdown("- a\n\n  ```form\n  B: c\n  D: e\n  ```\n- f")).toBe("- a\n\n  **B**\\\n  c\n\n  **D**\\\n  e\n\n- f");
    expect(formsAsMarkdown("> ```form\n> B: c\n> D:\n> ```")).toBe("> **B**\\\n> c\n>\n> **D**");
  });

  it("does not run into what stands right beside it", () => {
    const form = "```form\nB: c\n```";
    expect(formsAsMarkdown(`Intro\n${form}\nEnd`)).toBe("Intro\n\n**B**\\\nc\n\nEnd");
    expect(formsAsMarkdown(`| a |\n| - |\n${form}`)).toBe("| a |\n| - |\n\n**B**\\\nc");
    expect(formsAsMarkdown("> Intro\n> ```form\n> B: c\n> ```\nEnd")).toBe("> Intro\n>\n> **B**\\\n> c\n>\nEnd".replace(">\n> **B", "> \n> **B"));
  });

  it("takes no longer behind a long line", () => {
    const note = (length: number) => `${"a".repeat(length)}\n\n\`\`\`form\nB: c\n\`\`\``;
    const took = (text: string) => {
      const start = performance.now();
      formsAsMarkdown(text);
      return performance.now() - start;
    };
    took(note(1000));
    expect(took(note(400_000))).toBeLessThan(2000);
  });

  it("is found behind a file's first mark, and with the line breaks of Windows", () => {
    expect(formsAsMarkdown("\ufeff```form\nA: b\n```\n\nEnd")).toBe("\ufeff**A**\\\nb\n\nEnd");
    expect(formsAsMarkdown("```form\r\nName: Ada\r\n[x] Ok\r\n```\r\n\r\nEnd")).toBe("**Name**\\\nAda\n\n☑ Ok\r\n\r\nEnd");
  });

  it("keeps the spaces in an answer", () => {
    expect(markdownToClipboardHtml("```form\nCode (long answer):\n    def f():\n        return  1\n```")).toBe("<p><strong>Code</strong><br>\ndef f():<br>\n\u00a0\u00a0\u00a0\u00a0return\u00a0 1</p>");
  });

  it.each(["```form\nName: a\n\n## Budget\n\n- one\n", "```form\nName: a", "```form\n", "> ```form\n> A: b\n>\n\nz"])("leaves one that nothing closes: %j", (note) => {
    expect(formsAsMarkdown(note)).toBe(note);
  });

  it("leaves everything else as it is", () => {
    const note = "The form below.\n\n```js\nform\n```\n\n````md\n" + FORM + "\n````\n";
    expect(formsAsMarkdown(note)).toBe(note);
  });
});
