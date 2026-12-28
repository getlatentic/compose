import { expect, it } from "vitest";

import { encodingChoices } from "./textEncodings";

it("every encoding offered is a standard one, and offered once", () => {
  const names = encodingChoices("UTF-8").map(({ name }) => name);
  expect(new Set(names).size).toBe(names.length);
  for (const name of names) expect(new TextDecoder(name).encoding).toBe(name.toLowerCase());
});

it("an encoding in use that is not a common one is offered first", () => {
  expect(encodingChoices("ISO-8859-16")[0].name).toBe("ISO-8859-16");
  expect(encodingChoices("Big5")).toBe(encodingChoices("UTF-8"));
});
