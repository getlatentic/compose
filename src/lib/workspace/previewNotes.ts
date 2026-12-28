/**
 * The live copy of a note in the browser preview, which has one window: what
 * is typed is always the newest edit, and goes in the preview's workspace.
 */

import { ChangeSet, Text } from "@codemirror/state";
import { parseFrontmatter } from "@latentic/live-markdown";

import type { LiveNote, NoteState } from "../ipc/liveNotesClient";
import { vwRead, vwWrite } from "./virtualWorkspace";

const SAVED: NoteState = { isUnsaved: false, isAsking: false, isGone: false, error: null };
let views = 0;

export async function openPreviewNote(workspaceId: string, path: string): Promise<LiveNote> {
  const { content } = await vwRead(workspaceId, path);
  const written = parseFrontmatter(content).body;
  const body = written.replace(/\r\n?/g, "\n");
  let head = content.slice(0, content.length - written.length);
  let text = Text.of(body.split("\n"));
  let version = 0;
  const save = async (): Promise<NoteState> => {
    await vwWrite(workspaceId, path, head + text.toString(), null);
    return SAVED;
  };
  return {
    view: ++views,
    start: { version, head, body },
    state: SAVED,
    async push(_, edits) {
      for (const edit of edits) text = ChangeSet.fromJSON(edit).apply(text);
      version += edits.length;
      await save();
      return { kind: "taken", version };
    },
    since: async () => ({ kind: "behind", updates: [] }),
    listen: () => () => {},
    async setHead(next) {
      head = next;
      await save();
    },
    save,
    resolve: save,
    close: async () => {},
    discard: async () => {},
  };
}
