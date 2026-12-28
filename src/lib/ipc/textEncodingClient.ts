import { invokeFile, type WorkspaceWriteResult } from "./filesClient";

/**
 * Files that are text but not UTF-8: read converted, and saved as UTF-8 when
 * the writer asks. Desktop only: the browser preview's files are strings, so
 * none of them is ever reported as not UTF-8.
 */

/** A file by the container that lists it. */
export type TextFile =
  | { readonly kind: "workspace"; readonly workspaceId: string; readonly relativePath: string }
  | { readonly kind: "external"; readonly path: string };

export interface ConvertedText {
  readonly content: string;
  /** The encoding the text was read as, such as `windows-1252`. */
  readonly encoding: string;
  /** Some characters could not be read and are `�`. */
  readonly damaged: boolean;
  readonly lastModifiedMs: number;
}

/** The file's text read as `encoding`, or as the likeliest one when null. */
export function readOtherEncoding(file: TextFile, encoding: string | null): Promise<ConvertedText> {
  return invokeFile<ConvertedText>("text_read_other_encoding", { file, encoding });
}

/** Save the file as UTF-8. Refused if it changed since `shown` was read. */
export function convertToUtf8(file: TextFile, shown: ConvertedText): Promise<WorkspaceWriteResult> {
  return invokeFile<WorkspaceWriteResult>("text_convert_to_utf8", {
    file,
    encoding: shown.encoding,
    expectedLastModifiedMs: shown.lastModifiedMs,
  });
}
