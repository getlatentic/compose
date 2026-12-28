// @vitest-environment jsdom
import { beforeEach, expect, it, vi } from "vitest";

vi.mock("../../lib/ipc/liveNotesClient", async () => (await import("../../testing/appForTests")).liveNotesClient);

import { app } from "../../testing/appForTests";
import { bufferOf, openWorkspaces, settled, store, typeIn, workspace } from "../../testing/openNotesForTests";
import { useWorkspaceStore } from "../workspaceStore";
import { appendUserChatMessage, startRun } from "../workspace/chatRun";
import { appendAssistantSuggestions, prepareWorkspaceSuggestionDrafts } from "../workspace/suggestions";

const NOTE = "---\ntitle: Ọjọ́\n---\nBọ́lá went home.\n";
const bytes = (text: string) => new TextEncoder().encode(text).length;

/** The assistant suggests `replacement` for `original`. Gives the suggestion's id. */
function suggest(original: string, replacement: string): string {
  const start = bytes(NOTE.slice(0, NOTE.indexOf(original)));
  const range = { start, end: start + bytes(original) };
  const { drafts } = prepareWorkspaceSuggestionDrafts(workspace(), [{ filePath: "a.md", range, replacement, title: "Better" }]);
  const started = startRun(appendUserChatMessage(workspace().chatThread, "Improve", null), "run-1");
  const chatThread = appendAssistantSuggestions(started, "run-1", drafts, 1);
  useWorkspaceStore.setState({ workspaces: [{ ...workspace(), chatThread }] });
  return chatThread.messages[1].suggestions![0].id;
}

const statusOf = (id: string) => workspace().chatThread.messages[1].suggestions!.find((item) => item.id === id)!.status;

beforeEach(async () => {
  app.reset();
  await openWorkspaces({ files: { "a.md": NOTE } });
});

it("an accepted suggestion is made in the note, at its place below the front matter", async () => {
  const id = suggest("home", "ilé");
  store().acceptSuggestedEdit(id);
  expect(bufferOf("a.md").content).toBe(NOTE.replace("home", "ilé"));
  expect(statusOf(id)).toBe("accepted");
  await settled();
  await app.autosave();
  expect(app.files.get("ws/a.md")).toBe(NOTE.replace("home", "ilé"));
});

it("one made for a text that has changed since changes nothing", () => {
  const id = suggest("home", "ilé");
  typeIn("a.md", "Yesterday ");
  store().acceptSuggestedEdit(id);
  expect(statusOf(id)).toBe("stale");
  expect(bufferOf("a.md").content).toBe(NOTE.replace("Bọ́lá", "Yesterday Bọ́lá"));
});
