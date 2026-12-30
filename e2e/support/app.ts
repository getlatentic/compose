import { mkdtemp, mkdir, readFile, rm, writeFile, readdir, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import type { Browser, BrowserContext, Page } from "playwright";
import { ScriptedAgent } from "./agent";
import { Bridge } from "./bridge";
import { exportPdfNatively } from "./native";
import { nativeStub } from "./nativeStubs";
import { tauriShim } from "./tauriShim";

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
  /** Have a scripted agent, with its changes reviewed first or not. */
  agent?: { reviewEdits: boolean };
}

const FIRST_WINDOW = "main";

/** Compose over a private profile and a private workspace folder. `page` is its first window. */
export class ComposeApp {
  readonly unhandled: string[] = [];
  readonly calls: { cmd: string; args: unknown }[] = [];
  workspaceId = "";
  /** What the Save dialog answers next: a path, or null for Cancel. */
  savePath: string | null = null;
  /** What the folder dialog answers next: a path, or null for Cancel. */
  folderPath: string | null = null;
  /** The page of each open window, by its label. */
  private readonly windows = new Map<string, Page>();
  private windowsSoFar = 1;
  /** Files the system asked Compose to open and it has not taken yet. */
  private toOpen: string[] = [];
  /** Text sent from another app's Services menu that no window has taken yet. */
  private toNote: string[] = [];

  private constructor(
    readonly page: Page,
    readonly root: string,
    readonly workspaceDir: string,
    readonly bridge: Bridge,
    private readonly context: BrowserContext,
    private readonly url: string,
    private readonly scripted: ScriptedAgent | null,
  ) {}

  /** The agent the app was launched with. */
  get agent(): ScriptedAgent {
    if (!this.scripted) throw new Error("launch with `agent` to have one");
    return this.scripted;
  }

  static async launch(browser: Browser, baseUrl: string, options: LaunchOptions = {}): Promise<ComposeApp> {
    const root = await mkdtemp(join(tmpdir(), "compose-e2e-"));
    const workspaceDir = join(root, "workspace");
    await mkdir(workspaceDir, { recursive: true });
    for (const folder of options.folders ?? []) await mkdir(join(workspaceDir, folder), { recursive: true });
    for (const [path, content] of Object.entries(options.files ?? {})) {
      await mkdir(dirname(join(workspaceDir, path)), { recursive: true });
      await writeFile(join(workspaceDir, path), content);
    }

    const agent = options.agent ? await ScriptedAgent.addTo(root) : null;
    const bridge = new Bridge(join(root, "profile"));
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();
    const app = new ComposeApp(page, root, workspaceDir, bridge, context, `${baseUrl}/${options.entry ?? "index.html"}`, agent);
    if (options.agent) {
      const prefs = JSON.stringify(ScriptedAgent.prefs(options.agent.reviewEdits));
      await context.addInitScript((saved) => localStorage.setItem("compose.harnessPrefs", saved), prefs);
    }

    const list = await bridge.mustCall<{ workspaces: { id: string }[] }>("workspace_add", { path: workspaceDir });
    app.workspaceId = list.workspaces[0].id;
    await bridge.mustCall("setup_complete_onboarding");

    // One that comes while the page loads or closes has nobody to hear it.
    bridge.onEvent = (event, payload, label) => void app.emit(event, payload, app.windows.get(label)).catch(() => undefined);
    await app.show(FIRST_WINDOW, page);
    return app;
  }

  private async show(label: string, page: Page): Promise<void> {
    this.windows.set(label, page);
    await page.exposeFunction("__e2eInvoke", (cmd: string, args: Record<string, unknown>) => this.route(cmd, args, label));
    await page.addInitScript(tauriShim(label));
    await page.goto(this.url);
  }

  private nextLabel(): string {
    this.windowsSoFar += 1;
    return `${FIRST_WINDOW}-${this.windowsSoFar}`;
  }

  /** File → New Window. */
  async newWindow(): Promise<Page> {
    const label = this.nextLabel();
    await this.bridge.call("new_window", {}, label);
    const page = await this.context.newPage();
    await this.show(label, page);
    return page;
  }

  /** What `window_open` does: another window, on this folder. */
  private async openWindow(workspaceId: string): Promise<void> {
    const label = this.nextLabel();
    await this.bridge.call("workspace_switch", { workspaceId }, label);
    await this.show(label, await this.context.newPage());
  }

  /** The window that `open` has the app open, once its note is drawn. */
  async windowOpenedBy(open: () => Promise<void>): Promise<Page> {
    const [page] = await Promise.all([this.context.waitForEvent("page"), open()]);
    await page.waitForSelector(".cm-content");
    return page;
  }

  async closeWindow(page: Page): Promise<void> {
    const label = [...this.windows].find(([, open]) => open === page)?.[0];
    if (!label) throw new Error("this window is not open");
    this.windows.delete(label);
    // The WebKit build for macOS 27 never answers a page's close. An empty page runs nothing either.
    await page.goto("about:blank");
    await this.bridge.call("close_window", {}, label);
  }

  /** One IPC call: the stub for a native-only command, else the real Rust command. */
  private async route(cmd: string, args: Record<string, unknown>, label: string): Promise<{ ok: unknown } | { err: unknown }> {
    this.calls.push({ cmd, args });
    if (cmd === "plugin:dialog|save") return { ok: this.savePath };
    if (cmd === "plugin:dialog|open") return { ok: this.folderPath };
    if (cmd === "drain_pending_service_text") return { ok: this.toNote.splice(0) };
    if (cmd === "drain_pending_open_urls") return { ok: this.toOpen.splice(0) };
    if (cmd === "document_export_pdf") return exportPdfNatively(join(this.root, "profile"), args);
    if (cmd === "window_open") {
      await this.openWindow(args.workspaceId as string);
      return { ok: null };
    }
    const ofAgent = this.scripted?.answer(cmd);
    if (ofAgent !== undefined) return { ok: ofAgent };
    const stub = nativeStub(cmd);
    if (stub) return { ok: stub(args) };
    const reply = await this.bridge.call(cmd, args, label);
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

  /** Another app's Services → New Note in Compose, with `page` in front. */
  async noteFromAnotherApp(text: string, page: Page): Promise<void> {
    this.toNote.push(text);
    await this.emit("compose:new-note-from-selection", null, page);
  }

  /** An event from the app to a window. */
  async emit(event: string, payload: unknown, page: Page = this.page): Promise<void> {
    await page.evaluate(([name, sent]) => (window as unknown as E2eWindow).__e2e.emit(name as string, sent), [event, payload]);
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
