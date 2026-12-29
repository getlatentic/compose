import {
  applyReviewChange,
  reviewCleanup,
  reviewDiff,
  snapshotDiff,
  type Accepted,
  type ReviewFileChange,
  type SandboxChange,
} from "../../lib/ipc/reviewClient";
import { appendAppliedChanges, appendReviewChangeSuggestions, markWorkspaceSuggestion, warnOfOtherFile } from "../workspace/suggestions";
import { applyScanResult } from "../workspace/files";
import type { RunPlan } from "../workspace/runFolders";
import type { Workspace, WorkspaceChatThread, WorkspaceDocumentSuggestion, WorkspaceReviewSuggestionDraft } from "../workspace/types";
import { scanWorkspace } from "../../lib/ipc/filesClient";
import { errorMessage, updateWorkspace } from "./internals";
import { followMove } from "./moves";
import { asOwnWork } from "./ownWork";
import { persistComments } from "./commentSaves";
import { saveTypedText } from "./typedText";
import type { WorkspaceStoreGet, WorkspaceStoreSet } from "./types";
import { showErrorToast } from "../../features/toast/toastStore";

/** Map a clone-diff file change into a pending review suggestion draft. */
export function reviewChangeToDraft(change: ReviewFileChange & { workspaceId?: string }): WorkspaceReviewSuggestionDraft {
  const kind =
    change.kind === "created" ? "create" : change.kind === "deleted" ? "delete" : "rewrite";
  return {
    kind,
    workspaceId: change.workspaceId,
    filePath: change.relativePath,
    ...(change.renamedFrom ? { renamedFrom: change.renamedFrom } : {}),
    originalText: change.originalText,
    newText: change.newText,
    originalSize: change.originalSize,
    newSize: change.newSize,
    previewOmitted: change.previewOmitted,
    stale: change.stale,
  };
}

/** Find a suggestion by id across a workspace's chat messages. */
export function findWorkspaceSuggestion(
  workspace: Workspace,
  suggestionId: string,
): WorkspaceDocumentSuggestion | null {
  for (const message of workspace.chatThread.messages) {
    const found = message.suggestions?.find((suggestion) => suggestion.id === suggestionId);
    if (found) {
      return found;
    }
  }
  return null;
}

/** Count still-pending file-level (clone-gate) suggestions for a run. */
function pendingReviewSuggestionCount(workspace: Workspace, runId: string): number {
  let count = 0;
  for (const message of workspace.chatThread.messages) {
    for (const suggestion of message.suggestions ?? []) {
      if (
        suggestion.runId === runId &&
        suggestion.kind !== "replace" &&
        suggestion.status === "pending"
      ) {
        count += 1;
      }
    }
  }
  return count;
}

/**
 * A newer run started from these proposals and its own proposal now holds
 * them: retire the ones still waiting, so the writer reviews each change
 * once, against the newest version, and free their sandboxes once nothing
 * else waits on them. One the writer accepted or rejected during the run
 * keeps that decision.
 */
export function retireCarriedProposals(
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
  workspaceId: string,
  suggestionIds: readonly string[],
) {
  if (suggestionIds.length === 0) return;
  const workspace = get().workspaces.find((item) => item.id === workspaceId);
  const stillWaiting = (workspace?.chatThread.messages ?? [])
    .flatMap((message) => message.suggestions ?? [])
    .filter((suggestion) => suggestionIds.includes(suggestion.id) && suggestion.status === "pending");
  if (stillWaiting.length === 0) return;
  set((state) => ({
    workspaces: updateWorkspace(state.workspaces, workspaceId, (item) =>
      stillWaiting.reduce(
        (current, suggestion) =>
          markWorkspaceSuggestion(current, suggestion.id, "replaced", "Carried into the newer proposal below.", Date.now()),
        item,
      ),
    ),
  }));
  const runIds = new Set(stillWaiting.map((suggestion) => suggestion.runId));
  for (const runId of runIds) maybeCleanupReview(get, workspaceId, runId);
}

/** Discard a run's review sandbox once no file-level changes remain pending. */
export function maybeCleanupReview(get: WorkspaceStoreGet, workspaceId: string, runId: string) {
  const workspace = get().workspaces.find((item) => item.id === workspaceId);
  if (workspace && pendingReviewSuggestionCount(workspace, runId) === 0) {
    void reviewCleanup(runId).catch(() => {
      // best-effort — the sandbox is a temp dir the OS reclaims anyway
    });
  }
}

export interface FinishedRun {
  /** The folder of the run's chat. */
  readonly workspaceId: string;
  readonly runId: string;
  readonly plan: RunPlan;
  readonly cancelled: boolean;
}

/**
 * After a run finishes, surface what it changed in the chat, by where its plan
 * lands it:
 *  - `proposed`: diff the sandbox against the live folders and attach the
 *    changes as **pending** accept/reject suggestions (nothing has touched the
 *    real files yet);
 *  - `applied`: put them in the real files now;
 *  - `inPlace`: the agent already edited the real files, so diff the pre-run
 *    baseline against them and attach the changes as **informational** applied
 *    diffs (undo via version history).
 * Resolves true once a run's proposal is in: it supersedes what its sandbox
 * started with.
 */
export async function finishReviewRun(set: WorkspaceStoreSet, get: WorkspaceStoreGet, run: FinishedRun): Promise<boolean> {
  const { workspaceId, runId, plan, cancelled } = run;
  switch (plan.landing) {
    case "proposed":
      return finishCloneReview(set, workspaceId, runId, cancelled);
    case "applied":
      await applySandbox(set, get, workspaceId, runId);
      return false;
    case "inPlace":
      await finishSnapshotReview(set, workspaceId, runId, cancelled);
      return false;
    case "none":
      if (plan.editGuard === "clone") await reviewCleanup(runId).catch(() => {});
      return false;
  }
}

/** What a run changed in its sandbox, or null with the sandbox gone where that
 *  cannot be told. */
async function sandboxChanges(runId: string): Promise<SandboxChange[] | null> {
  try {
    return await reviewDiff(runId);
  } catch (error) {
    showErrorToast(errorMessage(error, "Could not compare the assistant's changes"));
    await reviewCleanup(runId).catch(() => {});
    return null;
  }
}

function addToChat(set: WorkspaceStoreSet, workspaceId: string, change: (thread: WorkspaceChatThread) => WorkspaceChatThread) {
  set((state) => ({
    workspaces: updateWorkspace(state.workspaces, workspaceId, (workspace) => ({
      ...workspace,
      chatThread: change(workspace.chatThread),
    })),
  }));
}

/** Clone gate: real files untouched mid-run; the diff becomes pending edits. */
async function finishCloneReview(
  set: WorkspaceStoreSet,
  workspaceId: string,
  runId: string,
  cancelled: boolean,
): Promise<boolean> {
  if (cancelled) {
    await reviewCleanup(runId).catch(() => {});
    return false;
  }
  const changes = await sandboxChanges(runId);
  if (!changes) return false;
  if (changes.length === 0) {
    await reviewCleanup(runId).catch(() => {});
    return true;
  }
  const drafts = changes.map(reviewChangeToDraft);
  addToChat(set, workspaceId, (thread) => appendReviewChangeSuggestions(thread, runId, drafts, Date.now()));
  return true;
}

/**
 * Put what a run did on its copies in the real files, as the user asked for no
 * review. One whose file the user changed meanwhile is left for them to decide,
 * and with it every deletion, which come last: it may be the other half of a move.
 * A stopped run keeps what it did so far, as one that edits in place does.
 */
async function applySandbox(set: WorkspaceStoreSet, get: WorkspaceStoreGet, workspaceId: string, runId: string): Promise<void> {
  // What is typed and not in the file yet is a change of the user's too.
  await saveTypedText(get);
  const changes = await sandboxChanges(runId);
  if (!changes) return;
  const applied: SandboxChange[] = [];
  const left: SandboxChange[] = [];
  for (const change of changes) {
    const isHeld = change.kind === "deleted" && left.length > 0;
    const outcome = change.stale ? "changedSince" : isHeld ? "failed" : await putInPlace(set, get, runId, change).catch(() => "failed" as const);
    if (outcome === "applied") applied.push(change);
    else left.push({ ...change, stale: outcome === "changedSince" });
  }
  addToChat(set, workspaceId, (thread) => {
    const told = appendAppliedChanges(thread, runId, applied.map(reviewChangeToDraft));
    return appendReviewChangeSuggestions(told, runId, left.map(reviewChangeToDraft), Date.now());
  });
  await Promise.all([...new Set(applied.map((change) => change.workspaceId))].map((id) => rescan(set, id)));
  maybeCleanupReview(get, workspaceId, runId);
}

/** Accepts the change, and follows the notes and folders it renames on the way. */
async function putInPlace(
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
  runId: string,
  { workspaceId, relativePath, renamedFrom }: Pick<SandboxChange, "workspaceId" | "relativePath" | "renamedFrom">,
): Promise<Accepted["outcome"]> {
  const accept = async () => {
    const accepted = await applyReviewChange(runId, { workspaceId, relativePath });
    if (accepted.outcome === "applied" && accepted.renamed.length > 0) {
      for (const { from, to } of accepted.renamed) followMove(set, get, workspaceId, from, to, Date.now());
      persistComments(get, workspaceId);
    }
    return accepted.outcome;
  };
  // The folder watch tells of a rename too, and must wait for this.
  return renamedFrom ? asOwnWork(workspaceId, [renamedFrom, relativePath], accept) : accept();
}

/** The watcher tells of a new file too, but late and best-effort: this shows it
 *  in the tree at once. */
async function rescan(set: WorkspaceStoreSet, workspaceId: string): Promise<void> {
  const entries = await scanWorkspace(workspaceId).catch(() => null);
  if (!entries) return;
  set((state) => ({ workspaces: updateWorkspace(state.workspaces, workspaceId, (workspace) => applyScanResult(workspace, entries)) }));
}

/**
 * Snapshot mode: the agent already edited the real files. Diff the pre-run
 * baseline against them and show the result as informational applied changes.
 * The baseline is freed once read. A diff failure is silent — the edits have
 * landed regardless, so there is no safety action to prompt; we just can't draw
 * the diff. (No-op in the browser, where `snapshotDiff` returns `[]`.)
 */
async function finishSnapshotReview(
  set: WorkspaceStoreSet,
  workspaceId: string,
  runId: string,
  cancelled: boolean,
): Promise<void> {
  if (cancelled) {
    await reviewCleanup(runId).catch(() => {});
    return;
  }
  let changes: ReviewFileChange[];
  try {
    changes = await snapshotDiff(runId);
  } catch {
    await reviewCleanup(runId).catch(() => {});
    return;
  }
  await reviewCleanup(runId).catch(() => {});
  if (changes.length === 0) {
    return;
  }
  const drafts = changes.map(reviewChangeToDraft);
  set((state) => ({
    workspaces: updateWorkspace(state.workspaces, workspaceId, (workspace) => ({
      ...workspace,
      chatThread: appendAppliedChanges(workspace.chatThread, runId, drafts),
    })),
  }));
}

const beingApplied = new Set<string>();
export const isBeingApplied = (suggestionId: string) => beingApplied.has(suggestionId);
/** Too soon after a warning for it to have been read, as in a double click. */
const UNREAD_MS = 1000;

/**
 * Apply one approved file-level change to disk through the run's review
 * session, then record the outcome on its suggestion. One whose file is another
 * by now goes on waiting, with a warning. Tears the sandbox down once nothing is pending.
 */
export async function applyFileReviewChange(
  set: WorkspaceStoreSet,
  get: WorkspaceStoreGet,
  workspaceId: string,
  suggestion: WorkspaceDocumentSuggestion,
): Promise<void> {
  const folderId = suggestion.workspaceId ?? workspaceId;
  const isUnread = suggestion.kind !== "replace" && suggestion.stale === true && Date.now() - suggestion.updatedAt < UNREAD_MS;
  if (beingApplied.has(suggestion.id) || isUnread) return;
  beingApplied.add(suggestion.id);
  try {
    // What is typed and not in the file yet is a change of the user's too.
    await saveTypedText(get);
    const renamedFrom = suggestion.kind === "rewrite" ? suggestion.renamedFrom : undefined;
    const change = { workspaceId: folderId, relativePath: suggestion.filePath, renamedFrom };
    const outcome = await putInPlace(set, get, suggestion.runId, change);
    if (outcome === "changedSince") {
      set((state) => ({
        workspaces: updateWorkspace(state.workspaces, workspaceId, (workspace) => warnOfOtherFile(workspace, suggestion.id, Date.now())),
      }));
      showErrorToast(`“${suggestion.filePath}” has changed since this was shown. Accept again to go ahead.`, "Not accepted yet");
      return;
    }
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspaceId, (workspace) =>
        markWorkspaceSuggestion(workspace, suggestion.id, "accepted", null, Date.now()),
      ),
    }));
    await rescan(set, folderId);
  } catch (error) {
    const message = errorMessage(error, "Could not apply this change");
    set((state) => ({
      workspaces: updateWorkspace(state.workspaces, workspaceId, (workspace) =>
        markWorkspaceSuggestion(workspace, suggestion.id, "pending", message, Date.now()),
      ),
    }));
  } finally {
    beingApplied.delete(suggestion.id);
  }
  maybeCleanupReview(get, workspaceId, suggestion.runId);
}
