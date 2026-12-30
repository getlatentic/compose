// @vitest-environment jsdom
import { describe, expect, it } from "vitest";

import { collectHtmlDrawn } from "./htmlDrawn";

describe("the HTML of a note for an export", () => {
  it("is found by its source, at the top, in a quote and in an item", () => {
    expect(collectHtmlDrawn("<p>\na</p>\n\n> <p>\n> b</p>\n\n- c\n\n  <p>\n  d</p>")).toEqual({
      "<p>\na</p>": "<p>\na</p>",
      "<p>\nb</p>": "<p>\nb</p>",
      "<p>\nd</p>": "<p>\nd</p>",
    });
  });

  it("has no script and nothing that runs", () => {
    const [html] = Object.values(collectHtmlDrawn('<div>\n<script>a()</script>\n<img src="x" onerror="b()"><a href="javascript:c()">d</a>\n</div>'));
    expect(html).not.toMatch(/script|onerror/);
    expect(html).toContain("d</a>");
  });

  it("opens what a click opens", () => {
    expect(Object.values(collectHtmlDrawn("<details>\n<summary>a</summary>\nb\n</details>"))[0]).toContain("<details open");
  });

  it("keeps the words of HTML with a tag left open", () => {
    expect(Object.values(collectHtmlDrawn("<div>\nwords"))[0]).toContain("words");
  });

  it("has a break and a picture in the text, and leaves out other tags, comments and code", () => {
    expect(collectHtmlDrawn('a<br>b <img src="c.png"> <b>d</b>\n\n<!-- e -->\n\n```\n<p>f</p>\n```')).toEqual({ "<br>": "<br>", '<img src="c.png">': '<img src="c.png">', "<!-- e -->": "" });
  });

  it("keeps the words behind a comment", () => {
    expect(Object.values(collectHtmlDrawn("<!-- a --> Words"))[0]).toContain("Words");
  });

  it("keeps words in angle brackets, in the text and on a line", () => {
    expect(Object.values(collectHtmlDrawn("Dear <yourname>,"))).toEqual(["&lt;yourname&gt;"]);
    expect(Object.values(collectHtmlDrawn("<TODO>"))[0]).toContain("&lt;TODO&gt;");
    expect(Object.values(collectHtmlDrawn("Dear <your-name>,"))).toEqual(["&lt;your-name&gt;"]);
  });

  it("tells code apart by its spaces", () => {
    expect(Object.keys(collectHtmlDrawn("<pre>\n  a\n</pre>\n\nb\n\n<pre>\n        a\n</pre>"))).toHaveLength(2);
  });
});
