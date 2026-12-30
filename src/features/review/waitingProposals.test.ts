import { describe, expect, it } from "vitest";

import { createWorkspaceFromPath } from "../../app/workspace/workspaces";
import type { Workspace, WorkspaceChatMessage, WorkspaceDocumentSuggestion } from "../../app/workspace/types";
import { fileKey } from "../../app/workspace/chatFiles";
import { recordReviewDecision } from "./fileReviews";
import { liveEdits } from "./liveEdits";
import { notesToRead, waitingProposals } from "./waitingProposals";

const FOLDER = "notes";
const BEFORE = "---\ntags: [a]\n---\nTranscripts were analysed following Braun and Clarke, moving to named themes.\n";
const AFTER = "---\ntags: [a]\n---\nTranscripts were coded following Braun and Clarke (2006), moving to labelled themes.\n";

const base = { title: "Edit", statusMessage: null, createdAt: 1, updatedAt: 1, previewOmitted: false };

function rewrite(id: string, status: WorkspaceDocumentSuggestion["status"] = "pending", filePath = "a.md"): WorkspaceDocumentSuggestion {
  return { ...base, id, runId: `run-${id}`, filePath, status, kind: "rewrite", originalText: BEFORE, newText: AFTER, originalSize: 1, newSize: 1, stale: false };
}

function workspaceWith(suggestions: WorkspaceDocumentSuggestion[], open: Record<string, string> = {}): Workspace {
  const ws = { ...createWorkspaceFromPath("/tmp/notes"), id: FOLDER };
  const message: WorkspaceChatMessage = { id: "m1", role: "assistant", content: "Done.", activity: null, runId: "run-1", suggestions };
  const fileContents = Object.fromEntries(
    Object.entries(open).map(([path, content]) => [path, { content, conflict: false, dirty: false }]),
  );
  return { ...ws, fileContents, chatThread: { ...ws.chatThread, messages: [message] } };
}

describe("waitingProposals", () => {
  it("has nothing when no proposal is waiting", () => {
    expect(waitingProposals(workspaceWith([rewrite("s1", "accepted"), rewrite("s2", "rejected")]))).toEqual({ files: [], suggestionIds: [] });
  });

  it("starts the sandbox from an untouched proposal as the agent wrote it", () => {
    const waiting = waitingProposals(workspaceWith([rewrite("s1")], { "a.md": BEFORE }));
    expect(waiting).toEqual({ files: [{ workspaceId: FOLDER, relativePath: "a.md", content: AFTER }], suggestionIds: ["s1"] });
  });

  it("carries a new file, and a deletion as a missing file", () => {
    const created: WorkspaceDocumentSuggestion = { ...base, id: "c1", runId: "run-c", filePath: "Ideas/new.md", status: "pending", kind: "create", newText: "Idea.\n", newSize: 6 };
    const deleted: WorkspaceDocumentSuggestion = { ...base, id: "d1", runId: "run-d", filePath: "old.md", status: "pending", kind: "delete", originalText: "Old.\n", originalSize: 5, stale: false };
    expect(waitingProposals(workspaceWith([created, deleted], { "old.md": "Old.\n" })).files).toEqual([
      { workspaceId: FOLDER, relativePath: "Ideas/new.md", content: "Idea.\n" },
      { workspaceId: FOLDER, relativePath: "old.md", content: null },
    ]);
  });

  it("leaves out what the writer rejected and keeps the rest, front matter included", () => {
    let workspace = workspaceWith([rewrite("s1")], { "a.md": BEFORE });
    const body = BEFORE.slice(BEFORE.indexOf("Transcripts"));
    const review = { id: "s1", mode: "pending" as const, agentName: "", original: body, proposed: AFTER.slice(AFTER.indexOf("Transcripts")), kept: [], dropped: [] };
    const year = liveEdits(review, body).find((edit) => edit.added.includes("2006"));
    workspace = recordReviewDecision(workspace, "s1", year!.key, false).workspace;

    const [file] = waitingProposals(workspace).files;
    expect(file.content).toBe("---\ntags: [a]\n---\nTranscripts were coded following Braun and Clarke, moving to labelled themes.\n");
  });

  it("carries only the newest proposal per file, and leaves an older one waiting", () => {
    const waiting = waitingProposals(workspaceWith([rewrite("s1"), rewrite("s2"), rewrite("s3", "pending", "b.md")], { "a.md": BEFORE, "b.md": BEFORE }));
    expect(waiting.suggestionIds).toEqual(["s2", "s3"]);
  });

  it("reads a decided note whose tab is closed from disk, and never sends back what the writer rejected", () => {
    let workspace = workspaceWith([rewrite("s1")], { "a.md": BEFORE });
    const body = BEFORE.slice(BEFORE.indexOf("Transcripts"));
    const review = { id: "s1", mode: "pending" as const, agentName: "", original: body, proposed: AFTER.slice(AFTER.indexOf("Transcripts")), kept: [], dropped: [] };
    const year = liveEdits(review, body).find((edit) => edit.added.includes("2006"));
    workspace = recordReviewDecision(workspace, "s1", year!.key, false).workspace;
    const closed = { ...workspace, fileContents: {} };

    expect(notesToRead(closed)).toEqual([{ workspaceId: FOLDER, path: "a.md" }]);
    expect(waitingProposals(closed)).toEqual({ files: [], suggestionIds: [] });
    const [file] = waitingProposals(closed, new Map([[fileKey({ workspaceId: FOLDER, path: "a.md" }), BEFORE]])).files;
    expect(file.content).not.toContain("2006");
  });

  it("never puts an undecided proposal over what was typed since, in a closed note too", () => {
    const longer = { ...rewrite("s1"), originalText: `${BEFORE}\nThe end.\n`, newText: `${AFTER}\nThe end.\n` } as WorkspaceDocumentSuggestion;
    const chat = workspaceWith([longer]);
    expect(notesToRead(chat)).toEqual([{ workspaceId: FOLDER, path: "a.md" }]);
    const typed = `${BEFORE}\nThe end.\nTyped since.\n`;
    const [file] = waitingProposals(chat, new Map([[fileKey({ workspaceId: FOLDER, path: "a.md" }), typed]])).files;
    expect(file.content).toBe(`${AFTER}\nThe end.\nTyped since.\n`);
  });

  it("leaves a proposal waiting whose note is gone, or whose edit has no place in it any more", () => {
    const none = { files: [], suggestionIds: [] };
    expect(waitingProposals(workspaceWith([rewrite("s1")]))).toEqual(none);
    const rewritten = BEFORE.replace("were analysed following", "I read after");
    expect(waitingProposals(workspaceWith([rewrite("s1")], { "a.md": rewritten }))).toEqual(none);
  });

  it("leaves a new file waiting where there is one by now, and the deletion of a note that changed", () => {
    const created: WorkspaceDocumentSuggestion = { ...base, id: "c1", runId: "run-c", filePath: "new.md", status: "pending", kind: "create", newText: "Idea.\n", newSize: 6 };
    const deleted: WorkspaceDocumentSuggestion = { ...base, id: "d1", runId: "run-d", filePath: "old.md", status: "pending", kind: "delete", originalText: "Old.\n", originalSize: 5, stale: false };
    const chat = workspaceWith([created, deleted], { "new.md": "Mine.\n", "old.md": "Old, and more.\n" });
    expect(waitingProposals(chat)).toEqual({ files: [], suggestionIds: [] });
  });

  it("leaves one in doubt waiting, whose warning the next would not have, and the deletion that came with it", () => {
    const inDoubt = { ...rewrite("s1"), stale: true } as WorkspaceDocumentSuggestion;
    const deleted: WorkspaceDocumentSuggestion = { ...base, id: "d1", runId: "run-s1", filePath: "old.md", status: "pending", kind: "delete", originalText: "Old.\n", originalSize: 5, stale: false };
    const open = { "a.md": BEFORE, "old.md": "Old.\n" };
    expect(waitingProposals(workspaceWith([inDoubt, deleted], open)).files).toEqual([]);
    expect(waitingProposals(workspaceWith([rewrite("s1"), deleted], open)).suggestionIds).toEqual(["s1", "d1"]);
  });

  it("carries a new spelling, with the text of the note under its old one", () => {
    const renamed = { ...rewrite("s2", "pending", "B.md"), renamedFrom: "b.md" } as WorkspaceDocumentSuggestion;
    expect(notesToRead(workspaceWith([renamed]))).toEqual([{ workspaceId: FOLDER, path: "b.md" }]);
    expect(waitingProposals(workspaceWith([renamed], { "b.md": BEFORE })).files).toEqual([
      { workspaceId: FOLDER, relativePath: "B.md", content: AFTER, isRespelled: true },
    ]);
  });

  it("carries a change of the front matter, unless the writer changed it too", () => {
    const tagged = { ...rewrite("s1"), newText: BEFORE.replace("[a]", "[a, b]") } as WorkspaceDocumentSuggestion;
    const [file] = waitingProposals(workspaceWith([tagged], { "a.md": `${BEFORE}\nMore.\n` })).files;
    expect(file.content).toBe(`${BEFORE.replace("[a]", "[a, b]")}\nMore.\n`);
    expect(waitingProposals(workspaceWith([tagged], { "a.md": BEFORE.replace("[a]", "[c]") })).files).toEqual([]);
  });

  it("carries those of every folder of the run, each to its own, and no other's", () => {
    const inFolder = (id: string, workspaceId: string) => ({ ...rewrite(id), workspaceId });
    const chat = workspaceWith([rewrite("s1"), inFolder("s2", "reading"), inFolder("s3", "elsewhere")], { "a.md": BEFORE });
    const reading = { ...workspaceWith([], { "a.md": BEFORE }), id: "reading" };
    const waiting = waitingProposals(chat, new Map(), [chat, reading]);
    expect(waiting.suggestionIds).toEqual(["s1", "s2"]);
    expect(waiting.files.map((file) => file.workspaceId)).toEqual([FOLDER, "reading"]);
  });
});
