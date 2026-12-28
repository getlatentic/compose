/**
 * The live copy of a note in the browser preview, which has one window: what
 * is typed is always the newest edit, and goes in the preview's workspace.
 */

import { ChangeSet, Text } from "@codemirror/state";
import { parseFrontmatter } from "@latentic/live-markdown";

import type { LiveNote, NoteNews, NoteState } from "../ipc/liveNotesClient";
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
  let tell: ((news: NoteNews) => void) | null = null;
  const save = async (): Promise<NoteState> => {
    await vwWrite(workspaceId, path, head + text.toString());
    return SAVED;
  };
  const view = ++views;
  return {
    view,
    start: { version, head, body },
    state: SAVED,
    async push(_, edits) {
      for (const edit of edits) text = ChangeSet.fromJSON(edit).apply(text);
      tell?.({ from: version, updates: edits.map((edit) => ({ by: view, edits: edit })) });
      version += edits.length;
      await save();
      return { kind: "taken", version };
    },
    since: async () => ({ kind: "behind", updates: [] }),
    listen(onNews) {
      tell = onNews;
      return () => {
        tell = null;
      };
    },
    async setHead(next) {
      head = next;
      tell?.({ from: version++, updates: [{ by: null, edits: ChangeSet.empty(text.length).toJSON(), head }] });
      await save();
    },
    save,
    resolve: save,
    close: async () => {},
    discard: async () => {},
  };
}
