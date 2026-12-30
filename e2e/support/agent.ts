import { access, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

/** What the scripted agent does in its next run, by paths in its folder. */
export interface AgentWork {
  readonly write?: Readonly<Record<string, string>>;
  readonly remove?: readonly string[];
  /** New paths by the old ones. */
  readonly rename?: Readonly<Record<string, string>>;
  readonly say?: string;
  /** It has read the notes, and waits for {@link ScriptedAgent.goOn} to do the rest. */
  readonly isHeld?: boolean;
}

/** What a run gave the agent: its folder, the notes in it, and the prompt. */
export interface AgentSight {
  readonly cwd: string;
  readonly notes: Readonly<Record<string, string>>;
  readonly prompt: string;
}

const ID = "custom:scripted";
const PROGRAM = fileURLToPath(new URL("./scriptedAgent.mjs", import.meta.url));

/** The catalog entry of an agent the user added. */
const LISTING = {
  manifest: { id: ID, displayName: "Scripted", description: "", installHint: null },
  capabilities: {
    credentialRequired: false,
    previewsEdits: false,
    models: [],
    customModel: false,
    effort: false,
    maxTurns: false,
    login: false,
    customInstructions: false,
  },
  provider: null,
};
const READY = { harnessId: ID, ready: true, installed: true, version: null, authConfigured: true, error: null, details: {} };

/** The one agent of an app under test: the user's own, and scripted. */
export class ScriptedAgent {
  private constructor(private readonly folder: string) {}

  /** Adds it to a profile the app has not read yet. */
  static async addTo(root: string): Promise<ScriptedAgent> {
    const folder = join(root, "agent");
    const config = join(root, "profile", "config");
    await Promise.all([mkdir(folder, { recursive: true }), mkdir(config, { recursive: true })]);
    const record = { id: ID, displayName: "Scripted", kind: { type: "acp", command: process.execPath, args: [PROGRAM, folder] } };
    await writeFile(join(config, "custom_agents.json"), JSON.stringify({ version: 1, agents: [record] }));
    return new ScriptedAgent(folder);
  }

  /** The settings of a user who picked it. */
  static prefs(reviewEdits: boolean) {
    return { selectedHarnessId: ID, allowEdits: true, reviewEdits, customInstructions: "", harnessOptions: {} };
  }

  /** The answers of the catalog commands, which would look for real agents. */
  answer(cmd: string): unknown {
    if (cmd === "harness_list") return [LISTING];
    return cmd === "harness_readiness" ? READY : undefined;
  }

  async willDo(work: AgentWork): Promise<void> {
    await Promise.all(["go", "saw.json"].map((name) => rm(join(this.folder, name), { force: true })));
    await writeFile(join(this.folder, "do.json"), JSON.stringify(work));
  }

  /** Whether the run has read the notes. */
  async hasRead(): Promise<boolean> {
    return access(join(this.folder, "saw.json")).then(() => true, () => false);
  }

  async goOn(): Promise<void> {
    await writeFile(join(this.folder, "go"), "");
  }

  async saw(): Promise<AgentSight> {
    return JSON.parse(await readFile(join(this.folder, "saw.json"), "utf8")) as AgentSight;
  }
}
