import type { Workspace, WorkspaceFileBuffer } from "../../app/workspace/types";

/** Whether closing the file would lose what is typed in it: the user has not
 *  said which text to keep, the file is gone, saving failed, or the file could
 *  not be opened after a launch showed its text. */
export function isStuck({ note, dirty }: WorkspaceFileBuffer): boolean {
  return note ? note.isStuck : dirty;
}

/** The files of a workspace that are {@link isStuck}: the user is asked before
 *  they close. */
export function stuckBuffers({ fileContents }: Pick<Workspace, "fileContents">): WorkspaceFileBuffer[] {
  return Object.values(fileContents).filter(isStuck);
}
