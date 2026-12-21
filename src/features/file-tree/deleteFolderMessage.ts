function plural(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? "" : "s"}`;
}

/** The question a folder's delete asks: what goes with it, other files included. */
export function deleteFolderMessage(path: string, notes: number, otherFiles: number): string {
  if (notes === 0 && otherFiles === 0) {
    return `Delete the empty folder "${path}"?`;
  }
  if (otherFiles === 0) {
    return `Delete "${path}" and its ${plural(notes, "note")}? They move to trash.`;
  }
  const others = `${plural(otherFiles, "other file")}, such as images and PDFs`;
  const contents = notes === 0 ? others : `${plural(notes, "note")} and ${others}`;
  return `Delete "${path}" with its ${contents}? They move to trash.`;
}
