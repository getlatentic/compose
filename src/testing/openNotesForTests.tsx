import { EditorView } from "@codemirror/view";
import { CodeMirrorMarkdownEditor } from "@latentic/live-markdown";
import { act } from "@testing-library/react";

import { selectFocusedWorkspace } from "../app/store/activeWorkspace";
import { loadBufferIfMissing } from "../app/store/bufferLoader";
import { openWorkspaceFile } from "../app/workspace/tabs";
import type { Workspace } from "../app/workspace/types";
import { createLooseWorkspace, createWorkspaceFromPath, LOOSE_WORKSPACE_ID } from "../app/workspace/workspaces";
import { useWorkspaceStore } from "../app/workspaceStore";
import { registerShownEditor } from "../features/editor/registerShownEditor";
import { app } from "./appForTests";

export const store = () => useWorkspaceStore.getState();
export const workspace = (id = "ws") => store().workspaces.find((item) => item.id === id)!;
export const bufferOf = (path: string, id = "ws") => workspace(id).fileContents[path];

interface Seed {
  id?: string;
  files: Record<string, string>;
  folders?: string[];
  /** The tabs, all of the files when left out. The first is the active one. */
  open?: string[];
}

/** The page with these workspaces, their files on the app's disk, and their
 *  tabs open. The first workspace is the active one. */
export async function openWorkspaces(...seeds: Seed[]): Promise<void> {
  const workspaces = seeds.map(({ id = "ws", files, folders = [], open = Object.keys(files) }): Workspace => {
    const isLoose = id === LOOSE_WORKSPACE_ID;
    for (const [path, content] of Object.entries(files)) app.files.set(isLoose ? path : `${id}/${path}`, content);
    const base: Workspace = {
      ...(isLoose ? createLooseWorkspace() : createWorkspaceFromPath(`/tmp/${id}`)),
      id,
      scanState: "ready",
      folders,
      files: Object.keys(files).map((relativePath) => ({ relativePath, lastModifiedMs: 1, sizeBytes: 1 })),
    };
    return [...open].reverse().reduce(openWorkspaceFile, base);
  });
  useWorkspaceStore.setState({
    workspaces,
    activeWorkspaceId: workspaces[0].id,
    folderIds: [workspaces[0].id],
    chatFolderId: null,
    focusedArea: "workspace",
    navHistory: [],
    navIndex: -1,
    newNoteDir: "",
  });
  const { setState: set, getState: get } = useWorkspaceStore;
  await Promise.all(workspaces.flatMap(({ id, openFilePaths }) => openFilePaths.map((path) => loadBufferIfMissing(set, get, id, path))));
}

/** Types at the start of an open note, and tells the store. */
export function typeIn(path: string, text: string, id = "ws"): void {
  const { note } = bufferOf(path, id);
  if (!note) throw new Error(`${path} is not open`);
  note.document.edit({ from: 0, insert: text });
  note.refresh();
}

/** The editor on the note in front. */
export function ShownNote() {
  const path = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.activeFilePath ?? "");
  const shared = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.fileContents[path]?.note?.document);
  return <CodeMirrorMarkdownEditor mode="wysiwyg" value="" shared={shared} filePath={path} onChange={noChange} onFlushReady={registerShownEditor} />;
}

const noChange = () => {
  throw new Error("a note with a live copy has no onChange");
};

/** Types at the start of the editor. The store is not told yet. */
export function typeInEditor(container: HTMLElement, text: string): void {
  const view = EditorView.findFromDOM(container.querySelector(".cm-editor") as HTMLElement)!;
  act(() => view.dispatch({ changes: { from: 0, insert: text }, userEvent: "input.type" }));
}

/** jsdom lays nothing out: CodeMirror's measure of the caret finds no boxes. */
export function stubLayout(): void {
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
}

/** What a command waits for, until the test lets it go. */
export function held<T = void>() {
  let release!: (value: T) => void;
  const promise = new Promise<T>((resolve) => {
    release = resolve;
  });
  return { promise, release };
}

export const settled = () => act(() => new Promise<void>((resolve) => setTimeout(resolve, 5)));
