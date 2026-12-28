import { mkdtemp, mkdir, readFile, rm, writeFile, readdir, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import type { Browser, BrowserContext, Page } from "playwright";
import { Bridge } from "./bridge";
import { exportPdfNatively } from "./native";
import { nativeStub } from "./nativeStubs";
import { TAURI_SHIM } from "./tauriShim";

interface E2eWindow {
  __e2e: { emit(event: string, payload: unknown): void; menuLabels(): string[]; chooseMenuItem(label: string): void };
}

export interface LaunchOptions {
  /** Notes to create in the throwaway workspace, by relative path. */
  files?: Record<string, string | Uint8Array>;
  /** Empty folders to create. */
  folders?: string[];
  /** The page to open: the main window, or the quick-note window. */
  entry?: "index.html" | "capture.html";
}

/** A Compose window over a private profile and a private workspace folder. */
export class ComposeApp {
  readonly unhandled: string[] = [];
  readonly calls: { cmd: string; args: unknown }[] = [];
  workspaceId = "";
  /** What the Save dialog answers next: a path, or null for Cancel. */
  savePath: string | null = null;
  /** Files the system asked Compose to open and it has not taken yet. */
  private toOpen: string[] = [];

  private constructor(
    readonly page: Page,
    readonly root: string,
    readonly workspaceDir: string,
    readonly bridge: Bridge,
    private readonly context: BrowserContext,
  ) {}

  static async launch(browser: Browser, baseUrl: string, options: LaunchOptions = {}): Promise<ComposeApp> {
    const root = await mkdtemp(join(tmpdir(), "compose-e2e-"));
    const workspaceDir = join(root, "workspace");
    await mkdir(workspaceDir, { recursive: true });
    for (const folder of options.folders ?? []) await mkdir(join(workspaceDir, folder), { recursive: true });
    for (const [path, content] of Object.entries(options.files ?? {})) {
      await mkdir(dirname(join(workspaceDir, path)), { recursive: true });
      await writeFile(join(workspaceDir, path), content);
    }

    const bridge = new Bridge(join(root, "profile"));
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();
    const app = new ComposeApp(page, root, workspaceDir, bridge, context);

    const list = await bridge.mustCall<{ workspaces: { id: string }[] }>("workspace_add", { path: workspaceDir });
    app.workspaceId = list.workspaces[0].id;
    await bridge.mustCall("setup_complete_onboarding");

    await page.exposeFunction("__e2eInvoke", (cmd: string, args: Record<string, unknown>) => app.route(cmd, args));
    // One that comes while the page loads or closes has nobody to hear it.
    bridge.onEvent = (event, payload) => void app.emit(event, payload).catch(() => undefined);
    await page.addInitScript(TAURI_SHIM);
    await page.goto(`${baseUrl}/${options.entry ?? "index.html"}`);
    return app;
  }

  /** One IPC call: the stub for a native-only command, else the real Rust command. */
  private async route(cmd: string, args: Record<string, unknown>): Promise<{ ok: unknown } | { err: unknown }> {
    this.calls.push({ cmd, args });
    if (cmd === "plugin:dialog|save") return { ok: this.savePath };
    if (cmd === "drain_pending_open_urls") return { ok: this.toOpen.splice(0) };
    if (cmd === "document_export_pdf") return exportPdfNatively(join(this.root, "profile"), args);
    const stub = nativeStub(cmd);
    if (stub) return { ok: stub(args) };
    const reply = await this.bridge.call(cmd, args);
    if ("err" in reply && typeof reply.err === "string" && /not found/i.test(reply.err)) {
      this.unhandled.push(cmd);
    }
    return reply;
  }

  /** Choose `label` from the native menu the app has just opened. */
  async chooseFromNativeMenu(label: string): Promise<void> {
    await this.page.waitForFunction(
      (wanted) => (window as unknown as E2eWindow).__e2e.menuLabels().includes(wanted),
      label,
    );
    await this.page.evaluate((wanted) => (window as unknown as E2eWindow).__e2e.chooseMenuItem(wanted), label);
  }

  /** Right-click a tree row and choose `label` from the native menu it opens. */
  async chooseFromRowMenu(row: ReturnType<Page["locator"]>, label: string): Promise<void> {
    await row.click({ button: "right" });
    await this.chooseFromNativeMenu(label);
  }

  /** The tree row for a note or folder. */
  row(name: string) {
    return this.page.getByRole("navigation", { name: "Files" }).getByRole("button", { name, exact: true });
  }

  /** Trashed copies of notes, under the private profile (never in the workspace). */
  async trashed(): Promise<string[]> {
    const trash = join(this.root, "profile", "data", "trash");
    const vaults = await readdir(trash).catch(() => [] as string[]);
    const names: string[] = [];
    for (const vault of vaults) names.push(...(await readdir(join(trash, vault))));
    return names.sort();
  }

  /** Whether `relative` exists in the workspace on disk. */
  async exists(relative: string): Promise<boolean> {
    return stat(join(this.workspaceDir, relative)).then(() => true, () => false);
  }

  async read(relative: string): Promise<string> {
    return readFile(join(this.workspaceDir, relative), "utf8");
  }

  /** Every name directly in the workspace folder `relative` (case preserved). */
  async list(relative = ""): Promise<string[]> {
    return (await readdir(join(this.workspaceDir, relative))).sort();
  }

  async write(relative: string, content: string | Uint8Array): Promise<void> {
    await mkdir(dirname(join(this.workspaceDir, relative)), { recursive: true });
    await writeFile(join(this.workspaceDir, relative), content);
  }

  /** Open a file as Finder does: `path` is in the run's own folder, beside the workspace. */
  async openFromFinder(path: string): Promise<void> {
    this.toOpen.push(join(this.root, path));
    await this.emit("compose:open-external-file", null);
  }

  /** An event from the app to its window. */
  private async emit(event: string, payload: unknown): Promise<void> {
    await this.page.evaluate(([name, sent]) => (window as unknown as E2eWindow).__e2e.emit(name as string, sent), [event, payload]);
  }

  /** What the file watcher does after another app saved `relativePath`; the bridge has no watcher. */
  async reportChange(relativePath: string): Promise<void> {
    const { mtimeMs } = await stat(join(this.workspaceDir, relativePath));
    const payload = { workspaceId: this.workspaceId, kind: "modified", relativePath, lastModifiedMs: Math.floor(mtimeMs) };
    await this.bridge.mustCall("live_notes_look_at_files");
    await this.emit("workspace_fs", payload);
  }

  async close(): Promise<void> {
    await this.context.close();
    this.bridge.close();
    await rm(this.root, { recursive: true, force: true });
  }
}

/** Dialog helpers shared by the file-tree flows. */
export function modal(page: Page) {
  return page.locator(".cds--modal.is-visible");
}
