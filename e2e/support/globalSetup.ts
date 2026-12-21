import { createServer, type ViteDevServer } from "vite";
import type { TestProject } from "vitest/node";

const servers: ViteDevServer[] = [];

/**
 * Each server keeps its own dependency cache: two servers writing one
 * `node_modules/.vite` stall each other's first page load. `entry` is
 * transformed before the URL is handed out, so the dependency scan has
 * finished before a test opens a page.
 */
async function serve(configFile: string, cacheName: string, entry: string): Promise<string> {
  const server = await createServer({
    configFile: new URL(`../../${configFile}`, import.meta.url).pathname,
    cacheDir: new URL(`../../node_modules/.vite-${cacheName}`, import.meta.url).pathname,
    server: { port: 0, strictPort: false, host: "127.0.0.1", hmr: false },
    clearScreen: false,
    logLevel: "warn",
  });
  await server.listen();
  servers.push(server);
  await server.transformRequest(entry);
  const address = server.httpServer?.address();
  if (!address || typeof address === "string") throw new Error("vite did not report a port");
  return `http://127.0.0.1:${address.port}`;
}

/**
 * Two Vite dev servers for the whole run, as the app builds two pages: the main
 * window, and the quick-note window (its own config). Tests read the URLs from
 * `inject("baseUrl")` and `inject("captureUrl")`.
 */
export default async function setup(project: TestProject) {
  project.provide("baseUrl", await serve("vite.config.ts", "e2e-main", "/src/main.tsx"));
  project.provide("captureUrl", await serve("vite.capture.config.ts", "e2e-capture", "/src/capture/main.tsx"));
  return async () => {
    await Promise.all(servers.map((server) => server.close()));
  };
}

declare module "vitest" {
  export interface ProvidedContext {
    baseUrl: string;
    captureUrl: string;
  }
}
