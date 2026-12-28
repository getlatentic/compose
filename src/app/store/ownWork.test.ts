import { expect, it } from "vitest";

import { held } from "../../testing/openNotesForTests";
import { asOwnWork, inTurn } from "./ownWork";

const soon = () => new Promise((resolve) => setTimeout(resolve, 2));

function log() {
  const seen: string[] = [];
  return { seen, note: (name: string) => async () => void seen.push(name) };
}

it("applies a file event after our own work there, on the folder or on a note in it", async () => {
  const { seen, note } = log();
  const move = held();
  const moved = asOwnWork("w", ["Trips", "Travel"], async () => {
    await move.promise;
    seen.push("moved");
  });
  const inside = inTurn("w", "Trips/plan.md", note("inside"));
  await inTurn("w", "Trips.md", note("beside"));
  await inTurn("other", "Trips/plan.md", note("another workspace"));
  expect(seen).toEqual(["beside", "another workspace"]);
  move.release();
  await Promise.all([moved, inside]);
  expect(seen).toEqual(["beside", "another workspace", "moved", "inside"]);
});

it("applies the events of one path in the order they came, whatever each waits for", async () => {
  const { seen, note } = log();
  const save = held();
  const removed = inTurn("w", "a.md", async () => {
    await save.promise;
    seen.push("removed");
  });
  const created = inTurn("w", "a.md", note("created"));
  await soon();
  expect(seen).toEqual([]);
  save.release();
  await Promise.all([removed, created]);
  expect(seen).toEqual(["removed", "created"]);
});

it("one event that fails does not hold back the next", async () => {
  const { seen, note } = log();
  const failed = inTurn("w", "a.md", async () => {
    throw new Error("no");
  });
  const next = inTurn("w", "a.md", note("next"));
  await expect(failed).rejects.toThrow("no");
  await next;
  expect(seen).toEqual(["next"]);
});

it("does two pieces of our own work on one path one after the other", async () => {
  const { seen, note } = log();
  const first = held();
  const one = asOwnWork("w", ["a.md"], async () => {
    await first.promise;
    seen.push("one");
  });
  const two = asOwnWork("w", ["a.md", "b.md"], note("two"));
  await soon();
  expect(seen).toEqual([]);
  first.release();
  await Promise.all([one, two]);
  expect(seen).toEqual(["one", "two"]);
});
