import { saveTypedText } from "./typedText";
import type { SandboxFile } from "../../lib/ipc/harnessRunClient";
import { readFile } from "../../lib/ipc/filesClient";
import type { ReviewFeedback } from "../../features/review/reviewFeedback";
import { NO_WAITING_PROPOSALS, notesToRead, waitingProposals, type NoteTexts } from "../../features/review/waitingProposals";
import { fileKey, type ChatFile } from "../workspace/chatFiles";
import type { RunPlan } from "../workspace/runFolders";
import type { Workspace } from "../workspace/types";
import { finishReviewRun, retireCarriedProposals } from "./reviewFlow";
import { markReviewFeedbackSent } from "./reviewMarginSlice";
import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";

/**
 * The review side of one agent run, the same for every way a run starts:
 * the files its sandbox starts from, and what happens once the request is
 * sent and once the run ends.
 */
export interface ReviewRun {
  readonly sandboxFiles: readonly SandboxFile[];
  /** The run was accepted: the agent has now been told `feedback`. */
  sent(): void;
  /** The run ended: surface its changes and retire what it carried. */
  finished(cancelled: boolean): void;
}

interface ReviewRunStart {
  set: WorkspaceStoreSet;
  get: WorkspaceStoreGet;
  /** The folder of the chat. */
  workspace: Workspace;
  runId: string;
  plan: RunPlan;
  feedback: ReviewFeedback | null;
}

/** Read the closed notes {@link waitingProposals} needs; one that cannot be read is left out. */
async function readClosedNotes(files: readonly ChatFile[]): Promise<NoteTexts> {
  const texts = new Map<string, string>();
  await Promise.all(
    files.map(async (file) => {
      const read = await readFile(file.workspaceId, file.path).catch(() => null);
      if (read) texts.set(fileKey(file), read.content);
    }),
  );
  return texts;
}

/**
 * Prepare a run's review. A run whose changes wait for the writer starts from
 * the proposals still waiting, so the agent finds what its conversation says it
 * did, and its own proposal replaces them once it lands.
 */
export async function startReviewRun({ set, get, workspace, runId, plan, feedback }: ReviewRunStart): Promise<ReviewRun> {
  // The agent reads the files, so it must find what is on screen in them.
  await saveTypedText(get);
  const folders =
    plan.folders.length === 0
      ? [workspace]
      : get().workspaces.filter((item) => plan.folders.some(({ workspaceId }) => workspaceId === item.id));
  const waiting =
    plan.landing === "proposed"
      ? waitingProposals(workspace, await readClosedNotes(notesToRead(workspace, folders)), folders)
      : NO_WAITING_PROPOSALS;
  return {
    sandboxFiles: waiting.files,
    sent: () => markReviewFeedbackSent(set, workspace.id, feedback),
    finished: (cancelled) => {
      void finishReviewRun(set, get, { workspaceId: workspace.id, runId, plan, cancelled }).then((landed) => {
        if (landed) retireCarriedProposals(set, get, workspace.id, waiting.suggestionIds);
      });
    },
  };
}
