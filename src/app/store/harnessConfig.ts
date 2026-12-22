import type { EditGuard } from "../../lib/ipc/harnessRunClient";
import type { HarnessCapabilities, HarnessInfo } from "../../lib/ipc/harnessCatalogClient";
import type { HarnessRunOptions } from "./types";

/** Where the prefs live. Exported so a test can seed a malformed entry — and
 *  so the name is pinned: renaming it silently resets every user's settings. */
export const HARNESS_PREFS_KEY = "compose.harnessPrefs";

/** Compose's default permission mode per harness — its run policy, overridable
 * by the per-harness `permissionMode` setting. Claude runs fully headless (no
 * one to answer a prompt), so it bypasses; other harnesses use their own. A
 * default that lives at the Compose level, not baked into the adapter. */
function defaultPermissionMode(harnessId: string): string | undefined {
  return harnessId === "claude" ? "bypassPermissions" : undefined;
}

/**
 * Build a run's extra CLI args from config: the permission-mode setting (or
 * Compose's default), threaded to any harness through `RunTuning.extra_args`.
 * Returns the empty list when no mode applies, so the adapter keeps its default.
 */
export function harnessExtraArgs(harnessId: string, options: HarnessRunOptions): string[] {
  const mode = options.permissionMode ?? defaultPermissionMode(harnessId);
  return mode ? ["--permission-mode", mode] : [];
}

/** Whether a harness exposes a permission-mode control in Settings. Only Claude
 * Code has `--permission-mode` today (Codex uses `--full-auto`, bob its own
 * approval mode); a `supportsPermissionMode` capability on the catalog would
 * replace this id check once agent-harness declares it. */
export function supportsPermissionMode(harnessId: string): boolean {
  return harnessId === "claude";
}

/** Whether an agent has connectors of its own that a chat could be given: the
 * CLI agents load the MCP servers and apps the user set up for them. */
export function supportsConnectors(harnessId: string): boolean {
  return harnessId === "claude" || harnessId === "codex";
}

export interface HarnessPrefs {
  selectedHarnessId: string;
  allowEdits: boolean;
  /** Global edit-review mode, sticky across agents: true → review edits on a
   *  copy before they apply; false → apply directly (undoable via a snapshot). */
  reviewEdits: boolean;
  /** Global extra system-prompt instructions, applied to every agent that honors
   *  them (the openai-compatible adapters). Empty → none. */
  customInstructions: string;
  /** Keyed by harness id (`bob` / `claude` / `codex`). */
  harnessOptions: Record<string, HarnessRunOptions>;
}

/** Load the persisted harness selection + edit permission + per-harness run
 * options. Fresh start leaves the agent *unset* (`""`): boot derives it from the
 * first ready agent in Ollama-first order, and a "set up an agent" nudge shows if
 * none is ready (AI is optional). An explicit pick is persisted and always wins. */
export function loadHarnessPrefs(): HarnessPrefs {
  const fallback: HarnessPrefs = {
    selectedHarnessId: "",
    allowEdits: true,
    reviewEdits: false,
    customInstructions: "",
    harnessOptions: {},
  };
  if (typeof localStorage === "undefined") {
    return fallback;
  }
  try {
    const raw = localStorage.getItem(HARNESS_PREFS_KEY);
    if (!raw) {
      return fallback;
    }
    const parsed = JSON.parse(raw) as Partial<HarnessPrefs>;
    return {
      selectedHarnessId:
        typeof parsed.selectedHarnessId === "string" && parsed.selectedHarnessId
          ? parsed.selectedHarnessId
          : fallback.selectedHarnessId,
      allowEdits: typeof parsed.allowEdits === "boolean" ? parsed.allowEdits : fallback.allowEdits,
      reviewEdits:
        typeof parsed.reviewEdits === "boolean" ? parsed.reviewEdits : fallback.reviewEdits,
      customInstructions:
        typeof parsed.customInstructions === "string"
          ? parsed.customInstructions
          : fallback.customInstructions,
      harnessOptions:
        parsed.harnessOptions && typeof parsed.harnessOptions === "object"
          ? (parsed.harnessOptions as Record<string, HarnessRunOptions>)
          : fallback.harnessOptions,
    };
  } catch {
    return fallback;
  }
}

export function persistHarnessPrefs(prefs: HarnessPrefs) {
  if (typeof localStorage === "undefined") {
    return;
  }
  try {
    localStorage.setItem(HARNESS_PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // Best-effort; ignore quota / availability errors.
  }
}

/**
 * Capabilities for a harness, read from the loaded catalog — the source of
 * truth for credential gating and the options UI. Every credential/preview
 * branch reads this instead of comparing the harness id. Before the catalog
 * loads (browser preview, pre-bootstrap) it returns conservative no-capability
 * defaults; the loaded catalog then supplies the real ones.
 */
/**
 * Whether to inline file CONTENT into the prompt instead of a path reference.
 *
 * A trust policy about the model, not a capability of the adapter. Every
 * adapter that offers tools carries `read`/`glob`/`grep`/`list` — the
 * openai-compatible runtime included — so "can it fetch its own context" is
 * true everywhere and decides nothing. What varies is whether the model
 * reliably will, so this asks whether the run goes through Compose's own
 * runtime rather than a standalone agent that brought its own.
 */
export function inlinesFileContent(catalog: HarnessInfo[], harnessId: string): boolean {
  return catalog.find((entry) => entry.id === harnessId)?.provider != null;
}

/** The agent's name as the chat shows it, e.g. "Claude Code". */
export function harnessDisplayName(catalog: HarnessInfo[], harnessId: string | null): string {
  return catalog.find((entry) => entry.id === harnessId)?.displayName ?? "Assistant";
}

export function harnessCapabilitiesOf(
  catalog: HarnessInfo[],
  harnessId: string,
): HarnessCapabilities {
  const info = catalog.find((entry) => entry.id === harnessId);
  if (info) {
    return info.capabilities;
  }
  return {
    credentialRequired: false,
    previewsEdits: false,
    models: [],
    customModel: false,
    effort: false,
    maxTurns: false,
    login: false,
    customInstructions: false,
  };
}

/**
 * Pick the edit-review mode for a run. bob previews its own edits (no gate);
 * a read-only plan/ask run makes no edits to guard. A write-capable CLI harness
 * (Claude/Codex) runs in your REAL folder by default (`snapshot` — a pre-run
 * baseline makes every edit undoable from version history), so the agent sees
 * real paths, keeps one stable project identity, and its skills/memory line up.
 * Cloning to a throwaway copy fragments all of that (see review-guide). Strict
 * pre-approval (`clone` — work on a copy, approve the diff before it lands) is
 * opt-in via the global "Review changes before applying" toggle.
 */
export function editGuardFor(
  capabilities: HarnessCapabilities,
  allowEdits: boolean,
  reviewEdits: boolean,
): EditGuard {
  if (capabilities.previewsEdits) {
    return "none";
  }
  if (!allowEdits) {
    return "none";
  }
  return reviewEdits ? "clone" : "snapshot";
}
