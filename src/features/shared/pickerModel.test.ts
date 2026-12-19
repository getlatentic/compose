import { describe, expect, it } from "vitest";

import { MAX_ROWS, ROOM_BELOW_PX, filterSections, nextIndex, popoverPosition, previousIndex, sectionStarts, startIndex } from "./pickerModel";
import type { PickerSection } from "./pickerTypes";

const section = (title: string, ...labels: string[]): PickerSection => ({
  title,
  items: labels.map((label) => ({ id: label.toLowerCase(), label })),
});

describe("filterSections", () => {
  const sections = [section("Warm", "Paper", "Sepia"), section("Cool", "Graphite")];

  it("keeps everything for a blank query", () => {
    expect(filterSections(sections, "  ")).toEqual(sections);
  });

  it("matches labels case-insensitively and drops sections left empty", () => {
    const shown = filterSections(sections, "GRA");
    expect(shown.map((s) => s.title)).toEqual(["Cool"]);
  });

  it("stops at MAX_ROWS across sections", () => {
    const many = (n: number) => Array.from({ length: n }, (_, i) => `item${i}`);
    const shown = filterSections([section("A", ...many(100)), section("B", ...many(100))], "");
    expect(shown.map((s) => s.items.length)).toEqual([100, MAX_ROWS - 100]);
  });
});

describe("sectionStarts", () => {
  it("numbers each section's first option across the whole list", () => {
    expect(sectionStarts([section("A", "a", "b"), section("B", "c"), section("C", "d")])).toEqual([0, 2, 3]);
  });
});

describe("startIndex", () => {
  const items = section("A", "One", "Two").items;
  it("is the current choice, or the top when it is not listed", () => {
    expect(startIndex(items, "two")).toBe(1);
    expect(startIndex(items, "missing")).toBe(0);
  });
});

describe("moving the highlight", () => {
  it("stops at the last and first rows", () => {
    expect(nextIndex(1, 3)).toBe(2);
    expect(nextIndex(2, 3)).toBe(2);
    expect(previousIndex(1)).toBe(0);
    expect(previousIndex(0)).toBe(0);
  });
});

describe("popoverPosition", () => {
  const rect = { top: 100, bottom: 130, left: 20, width: 200 };

  it("opens downward when there is room below the button", () => {
    expect(popoverPosition(rect, 130 + ROOM_BELOW_PX + 1)).toEqual({ top: 134, left: 20, minInlineSize: 200 });
  });

  it("opens upward when the room below is exactly the minimum or less", () => {
    expect(popoverPosition(rect, 130 + ROOM_BELOW_PX)).toEqual({ bottom: 130 + ROOM_BELOW_PX - 100 + 4, left: 20, minInlineSize: 200 });
  });
});
