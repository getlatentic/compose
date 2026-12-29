import { expect, it } from "vitest";

import { placeByLine } from "./placeByLine";

const WINDOW = { width: 800, height: 600 };
const BOX = { width: 300, height: 200 };

it.each([
  ["under a line with room there", { left: 100, top: 80, bottom: 100 }, { left: 100, top: 106 }],
  ["over a line at the bottom", { left: 100, top: 500, bottom: 520 }, { left: 100, top: 294 }],
  ["inside the right edge", { left: 700, top: 80, bottom: 100 }, { left: 492, top: 106 }],
  ["inside the top, for a line out of view", { left: 100, top: -400, bottom: -380 }, { left: 100, top: 8 }],
])("goes %s", (_where, line, at) => expect(placeByLine(line, BOX, WINDOW)).toEqual(at));

it("keeps its top in a window too low for it", () => {
  expect(placeByLine({ left: 0, top: 50, bottom: 70 }, BOX, { width: 800, height: 150 }).top).toBe(8);
});
