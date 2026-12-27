import { EditorState } from "@codemirror/state";
import { fileText, keepLineEndings } from "@latentic/live-markdown";
import { describe, expect, it } from "vitest";

import { createWorkspaceFromPath } from "../../app/workspace/workspaces";
import type { Workspace, WorkspaceRewriteSuggestion } from "../../app/workspace/types";
import { recordReviewDecision } from "./fileReviews";
import { liveEdits, type FileReview, type LiveEdit } from "./liveEdits";
import { locateComment } from "./locateComment";
import { fileReviewOf, reviewBody, rewriteRecord } from "./reviewRecord";
import { waitingProposals } from "./waitingProposals";

const HEAD = "---\ntags: [a]\n---\n";
const BEFORE = `${HEAD}We recruited nurses.\n\nInterviews ran long.\n\nEthics approved.\n`;
const AFTER = `${HEAD}Participants were chosen.\n\nInterviews ran long.\nThey were taped.\n\nEthics approved (2019).\n`;

const windows = (text: string) => text.replace(/\n/g, "\r\n");

function rewrite(originalText: string, newText: string): WorkspaceRewriteSuggestion {
  return {
    id: "s1", runId: "run-1", filePath: "a.md", status: "pending", kind: "rewrite", title: "Edit", statusMessage: null,
    createdAt: 1, updatedAt: 1, previewOmitted: false, originalText, newText, originalSize: 1, newSize: 1, stale: false,
  };
}

function reviewOf(originalText: string, newText: string, mode: FileReview["mode"]): FileReview {
  return fileReviewOf({ ...rewriteRecord(rewrite(originalText, newText)), mode }, "Claude")!;
}

/** The note's body in an editor, which holds "\n" for every line ending. */
function open(file: string): EditorState {
  const body = file.slice(file.indexOf("---", 3) + 3).replace(/^\r?\n/, "");
  return EditorState.create({ doc: body, extensions: keepLineEndings(body) });
}

function takeAll(state: EditorState, edits: readonly LiveEdit[]): string {
  return fileText(state.update({ changes: edits.map(({ from, to, replacement }) => ({ from, to, insert: replacement })) }).state);
}

describe("reviewing a note with Windows line endings", () => {
  it.each([
    ["Windows", windows(BEFORE), windows(AFTER)],
    ["mixed", windows(BEFORE).replace("long.\r\n", "long.\n"), windows(AFTER).replace("long.\r\n", "long.\n")],
  ])("finds the same edits as with Unix ones, and takes every one either way: %s", (_name, before, after) => {
    const words = (edits: readonly LiveEdit[]) => edits.map(({ removed, added }) => [removed, added]);
    const unix = words(liveEdits(reviewOf(BEFORE, AFTER, "applied"), open(AFTER).doc.toString()));
    expect(unix.length).toBe(3);

    const written = open(after);
    const applied = liveEdits(reviewOf(before, after, "applied"), written.doc.toString());
    expect(words(applied)).toEqual(unix);
    expect(takeAll(written, applied)).toBe(fileText(open(before)));

    const waiting = open(before);
    const pending = liveEdits(reviewOf(before, after, "pending"), waiting.doc.toString());
    expect(words(pending)).toEqual(unix);
    expect(takeAll(waiting, pending)).toBe(fileText(open(after)));
  });

  it("offers the words an agent changed, not the line endings it wrote them with", () => {
    const edits = liveEdits(reviewOf(windows(BEFORE), AFTER, "applied"), open(AFTER).doc.toString());
    expect(edits).toEqual(liveEdits(reviewOf(BEFORE, AFTER, "applied"), open(AFTER).doc.toString()));
  });

  it("finds a comment on more than one line", () => {
    const note = open(windows(BEFORE)).doc.toString();
    const comment = { id: "c1", body: "?", selectedText: "nurses.\r\n\r\nInterviews", prefix: "We recruited ", suffix: " ran long.\r\n\r\nEthics" };
    expect(locateComment(note, comment)?.from).toBe(note.indexOf("nurses."));
  });

  it("carries a waiting proposal forward in the note's line endings, without what was rejected", () => {
    const [before, after] = [windows(BEFORE), windows(AFTER)];
    const workspace = createWorkspaceFromPath("/tmp/notes");
    const start: Workspace = {
      ...workspace,
      fileContents: { "a.md": { content: before, conflict: false, dirty: false, lastModifiedMs: 1, pendingChanges: [] } },
      chatThread: {
        ...workspace.chatThread,
        messages: [{ id: "m1", role: "assistant", content: "Done.", activity: null, runId: "run-1", suggestions: [rewrite(before, after)] }],
      },
    };
    const year = liveEdits(reviewOf(before, after, "pending"), reviewBody(before)).find((edit) => edit.added.includes("2019"));
    const decided = recordReviewDecision(start, "s1", year!.key, false).workspace;

    expect(waitingProposals(decided).files).toEqual([{ relativePath: "a.md", content: after.replace(" (2019)", "") }]);
  });
});
