/**
 * End-to-end tier: the real front end in WebKit (the engine Compose ships on),
 * talking to the real Rust IPC commands over a private profile and workspace.
 * See docs/e2e-testing.md. Run: `pnpm test:e2e` (after `pnpm build:e2e-bridge`).
 */
import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    include: ["e2e/**/*.e2e.test.ts"],
    environment: "node",
    globalSetup: ["e2e/support/globalSetup.ts"],
    fileParallelism: false,
    maxWorkers: 1,
    testTimeout: 30_000,
    hookTimeout: 60_000,
  },
});
