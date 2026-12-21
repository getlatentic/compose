import { createServer, type ViteDevServer } from "vite";
import type { TestProject } from "vitest/node";

let server: ViteDevServer | undefined;

/** One Vite dev server for the whole run; tests read its URL from `inject("baseUrl")`. */
export default async function setup(project: TestProject) {
  server = await createServer({
    configFile: new URL("../../vite.config.ts", import.meta.url).pathname,
    server: { port: 0, strictPort: false, host: "127.0.0.1", hmr: false },
    clearScreen: false,
    logLevel: "warn",
  });
  await server.listen();
  const address = server.httpServer?.address();
  if (!address || typeof address === "string") throw new Error("vite did not report a port");
  project.provide("baseUrl", `http://127.0.0.1:${address.port}`);
  return async () => {
    await server?.close();
  };
}

declare module "vitest" {
  export interface ProvidedContext {
    baseUrl: string;
  }
}
