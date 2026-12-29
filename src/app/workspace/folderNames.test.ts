import { expect, it } from "vitest";

import { distinctNames } from "./folderNames";

it("names two folders of the same name after the folders they are in", () => {
  const folders = ["/me/work/notes", "/me/Thesis", "/me/personal/notes"].map((path) => ({ path, name: path.split("/").pop()! }));
  expect(distinctNames(folders)).toEqual(["work/notes", "Thesis", "personal/notes"]);
  expect(distinctNames([{ name: "notes", path: "/notes" }])).toEqual(["notes"]);
});
