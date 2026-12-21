import { existsSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { afterAll, afterEach, beforeAll, expect, inject } from "vitest";
import { webkit, type Browser } from "playwright";
import { ComposeApp, type LaunchOptions } from "./app";

/**
 * The WebKit build Playwright launches. The one its own version expects when
 * installed; otherwise the newest build already in the cache, so a run never
 * needs a download.
 */
function webkitExecutable(): string | undefined {
  const cache = process.env.PLAYWRIGHT_BROWSERS_PATH ?? join(homedir(), "Library", "Caches", "ms-playwright");
  if (!existsSync(cache)) return undefined;
  const builds = readdirSync(cache)
    .filter((name) => /^webkit-\d+$/.test(name))
    .sort((a, b) => Number(b.slice(7)) - Number(a.slice(7)));
  const launcher = builds.map((name) => join(cache, name, "pw_run.sh")).find(existsSync);
  return launcher;
}

/**
 * One WebKit per test file; each test launches its own `ComposeApp` and the
 * returned `launch` closes every app it opened when the file finishes.
 */
export function useCompose() {
  let browser: Browser;
  const apps: ComposeApp[] = [];
  const thisTest: ComposeApp[] = [];

  beforeAll(async () => {
    const expected = webkit.executablePath();
    browser = await webkit.launch({
      headless: true,
      executablePath: existsSync(expected) ? undefined : webkitExecutable(),
    });
  });

  // A command nobody serves, or an error the app reported to its own log, means
  // a flow ran on a stand-in the suite does not know about, or hit a bug the
  // assertions did not look at.
  afterEach(() => {
    for (const app of thisTest.splice(0)) {
      expect(app.unhandled, "IPC commands neither the bridge nor a stub answered").toEqual([]);
      const reported = app.calls.filter((call) => call.cmd === "report_client_error");
      expect(reported, "errors the app reported to its error log").toEqual([]);
    }
  });

  afterAll(async () => {
    for (const app of apps.splice(0)) await app.close();
    await browser.close();
  });

  return async function launch(options?: LaunchOptions): Promise<ComposeApp> {
    const baseUrl = options?.entry === "capture.html" ? inject("captureUrl") : inject("baseUrl");
    const app = await ComposeApp.launch(browser, baseUrl, options);
    apps.push(app);
    thisTest.push(app);
    return app;
  };
}
