import { describe, expect, it } from "vitest";

import { deleteFolderMessage } from "./deleteFolderMessage";

describe("deleteFolderMessage", () => {
  it("names an empty folder", () => {
    expect(deleteFolderMessage("Talks", 0, 0)).toBe('Delete the empty folder "Talks"?');
  });

  it("counts the notes", () => {
    expect(deleteFolderMessage("Talks", 1, 0)).toBe('Delete "Talks" and its 1 note? They move to trash.');
    expect(deleteFolderMessage("Talks", 4, 0)).toBe('Delete "Talks" and its 4 notes? They move to trash.');
  });

  it("warns about files that are not notes", () => {
    expect(deleteFolderMessage("Talks", 4, 2)).toBe(
      'Delete "Talks" with its 4 notes and 2 other files, such as images and PDFs? They move to trash.',
    );
    expect(deleteFolderMessage("Talks", 1, 1)).toBe(
      'Delete "Talks" with its 1 note and 1 other file, such as images and PDFs? They move to trash.',
    );
  });

  it("warns when a folder holds only other files", () => {
    expect(deleteFolderMessage("Assets", 0, 3)).toBe(
      'Delete "Assets" with its 3 other files, such as images and PDFs? They move to trash.',
    );
  });
});
