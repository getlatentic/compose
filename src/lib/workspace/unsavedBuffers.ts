import type { Workspace } from "../../app/workspace/types";

/** The open notes of a workspace whose text cannot be put in their files: the
 *  user has not said which text to keep, the file is gone, or saving failed.
 *  Closing them loses it, so the user is asked first. */
export function stuckNotes({ fileContents }: Pick<Workspace, "fileContents">) {
  return Object.values(fileContents).flatMap(({ note }) => (note?.isStuck ? [note] : []));
}
