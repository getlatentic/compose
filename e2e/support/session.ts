import { existsSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { afterAll, beforeAll, inject } from "vitest";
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

  beforeAll(async () => {
    const expected = webkit.executablePath();
    browser = await webkit.launch({
      headless: true,
      executablePath: existsSync(expected) ? undefined : webkitExecutable(),
    });
  });

  afterAll(async () => {
    for (const app of apps.splice(0)) await app.close();
    await browser.close();
  });

  return async function launch(options?: LaunchOptions): Promise<ComposeApp> {
    const baseUrl = options?.entry === "capture.html" ? inject("captureUrl") : inject("baseUrl");
    const app = await ComposeApp.launch(browser, baseUrl, options);
    apps.push(app);
    return app;
  };
}
