import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

/** Where `cargo build --features e2e-bridge --bin e2e-bridge` puts the binary. */
export function bridgeBinaryPath(): string {
  const targetDir =
    process.env.CARGO_TARGET_DIR ?? fileURLToPath(new URL("../../target", import.meta.url));
  return `${targetDir}/debug/e2e-bridge`;
}

export type Reply = { ok: unknown } | { err: unknown };

interface Pending {
  resolve: (reply: Reply) => void;
  reject: (error: Error) => void;
}

/**
 * The real Rust IPC commands, one process per app launch, spoken to over
 * JSON lines (see src-tauri/src/e2e_bridge.rs). `profileDir` holds the run's
 * config and data, so nothing here can reach the user's real profile.
 */
export class Bridge {
  private readonly pending = new Map<number, Pending>();
  private nextId = 1;
  private readonly child: ChildProcessWithoutNullStreams;
  private readonly ready: Promise<void>;
  private failure: Error | null = null;

  /** Told of each event the app sends its windows. */
  onEvent: (event: string, payload: unknown, window: string) => void = () => {};

  constructor(profileDir: string) {
    this.child = spawn(bridgeBinaryPath(), [profileDir], { stdio: ["pipe", "pipe", "pipe"] });
    const lines = createInterface({ input: this.child.stdout });
    this.ready = new Promise<void>((resolve) => {
      lines.on("line", (line) => {
        const message = JSON.parse(line) as { id?: number; ready?: boolean; ok?: unknown; err?: unknown; event?: string; payload?: unknown; window?: string };
        if (message.ready) {
          resolve();
          return;
        }
        if (message.event !== undefined) {
          this.onEvent(message.event, message.payload, message.window ?? "main");
          return;
        }
        const entry = message.id === undefined ? undefined : this.pending.get(message.id);
        if (!entry || message.id === undefined) return;
        this.pending.delete(message.id);
        entry.resolve("err" in message ? { err: message.err } : { ok: message.ok });
      });
    });
    // The bridge has no window to hand the file watcher, so every scan says so. Expected.
    createInterface({ input: this.child.stderr }).on("line", (line) => {
      if (!line.includes("watcher manager not initialized")) process.stderr.write(`[bridge] ${line}\n`);
    });
    this.child.on("exit", (code) => {
      this.failure = new Error(`e2e-bridge exited with code ${code}`);
      for (const entry of this.pending.values()) entry.reject(this.failure);
      this.pending.clear();
    });
  }

  async call(cmd: string, args: unknown = {}, window = "main"): Promise<Reply> {
    await this.ready;
    if (this.failure) throw this.failure;
    const id = this.nextId++;
    return new Promise<Reply>((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.child.stdin.write(`${JSON.stringify({ id, cmd, args, window })}\n`);
    });
  }

  /** `call`, but a Rust error fails the caller — for test setup. */
  async mustCall<T>(cmd: string, args: unknown = {}): Promise<T> {
    const reply = await this.call(cmd, args);
    if ("err" in reply) throw new Error(`${cmd} failed: ${JSON.stringify(reply.err)}`);
    return reply.ok as T;
  }

  /** Whether the bridge registers this command (it answers "not found" otherwise). */
  async hosts(cmd: string): Promise<boolean> {
    const reply = await this.call(cmd, {});
    return !("err" in reply && typeof reply.err === "string" && /not found/i.test(reply.err));
  }

  /** The app quits: its last work is done when this ends. */
  async quit(): Promise<void> {
    const ended = new Promise((resolve) => this.child.once("exit", resolve));
    this.child.stdin.end();
    await ended;
  }

  close(): void {
    this.child.stdin.end();
    this.child.kill("SIGTERM");
  }
}
