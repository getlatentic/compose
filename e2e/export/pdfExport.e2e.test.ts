import { execFile } from "node:child_process";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { promisify } from "node:util";
import { describe, expect, it } from "vitest";
import { caretToDocEnd } from "../support/editor";
import { useCompose } from "../support/session";

const launch = useCompose();
const run = promisify(execFile);

describe("export to PDF", () => {
  it("writes a real PDF holding the note's text, including edits not yet saved", async () => {
    const app = await launch({ files: { "Report.md": "# Quarterly report\n\nRevenue grew steadily.\n" } });
    await app.page.waitForSelector(".cm-content");
    await caretToDocEnd(app.page);
    await app.page.keyboard.type("Typed after opening.");
    expect(await app.read("Report.md")).not.toContain("Typed after opening.");

    const out = join(app.root, "Report.pdf");
    app.savePath = out;
    await app.page.getByRole("button", { name: "Export" }).click();
    await app.chooseFromNativeMenu("PDF (.pdf)");

    await expect.poll(() => readFile(out).then((bytes) => bytes.length, () => 0), { timeout: 60_000 }).toBeGreaterThan(1000);
    const bytes = await readFile(out);
    expect(bytes.subarray(0, 5).toString()).toBe("%PDF-");
    const { stdout } = await run("pdftotext", [out, "-"]);
    expect(stdout).toContain("Quarterly report");
    expect(stdout).toContain("Revenue grew steadily.");
    expect(stdout).toContain("Typed after opening.");
    expect(stdout).not.toContain("Never typed this");
  });

  it("writes nothing when the Save dialog is cancelled", async () => {
    const app = await launch({ files: { "Report.md": "# Report\n" } });
    await app.page.waitForSelector(".cm-content");
    app.savePath = null;
    await app.page.getByRole("button", { name: "Export" }).click();
    await app.chooseFromNativeMenu("PDF (.pdf)");
    await app.page.waitForTimeout(800);
    expect(app.calls.some((call) => call.cmd === "document_export_pdf")).toBe(false);
    expect(await app.list()).toEqual(["Report.md"]);
  });
});
