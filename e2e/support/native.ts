import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

function nativeBinaryPath(): string {
  const targetDir =
    process.env.CARGO_TARGET_DIR ?? fileURLToPath(new URL("../../target", import.meta.url));
  return `${targetDir}/debug/e2e-native`;
}

/**
 * Run the shipped `document_export_pdf` in a real, windowless AppKit app
 * (src-tauri/src/e2e_native.rs), against the profile the bridge wrote.
 * Resolves with the command's own `{ok}` / `{err}` answer.
 */
export function exportPdfNatively(
  profileDir: string,
  args: Record<string, unknown>,
): Promise<{ ok: unknown } | { err: unknown }> {
  return new Promise((resolve, reject) => {
    const child = spawn(nativeBinaryPath(), [profileDir], { stdio: ["pipe", "pipe", "pipe"] });
    let out = "";
    let errText = "";
    const timer = setTimeout(() => {
      child.kill("SIGKILL");
      reject(new Error("e2e-native did not finish within 60s"));
    }, 60_000);
    child.stdout.on("data", (chunk: Buffer) => (out += chunk));
    child.stderr.on("data", (chunk: Buffer) => (errText += chunk));
    child.on("exit", (code) => {
      clearTimeout(timer);
      const line = out.trim().split("\n").filter(Boolean).at(-1);
      if (!line) return reject(new Error(`e2e-native exited ${code} with no answer: ${errText}`));
      resolve(JSON.parse(line) as { ok: unknown } | { err: unknown });
    });
    child.stdin.end(JSON.stringify(args));
  });
}
