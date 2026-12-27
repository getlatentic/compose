/**
 * `fileText` as an editor holds it. CodeMirror ends every line with "\n",
 * whatever the file has, so text from a file is compared with an editor's
 * text, or placed in it, only after this.
 */
export function editorText(fileText: string): string {
  return fileText.replace(/\r\n?/g, "\n");
}
