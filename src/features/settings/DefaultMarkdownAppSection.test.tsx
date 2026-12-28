// @vitest-environment jsdom
import { render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const handler = vi.hoisted(() => ({ markdownHandlerStatus: vi.fn(), setDefaultMarkdownHandler: vi.fn() }));
vi.mock("../../lib/ipc/defaultHandlerClient", () => handler);

import { DefaultMarkdownAppSection } from "./DefaultMarkdownAppSection";

describe("the default app for Markdown", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("names the app that opens Markdown now", async () => {
    handler.markdownHandlerStatus.mockResolvedValue({ isDefault: false, currentAppName: "TextEdit" });
    render(<DefaultMarkdownAppSection />);
    expect(await screen.findByText(/currently open with TextEdit\./)).toBeTruthy();
  });

  it("says when no app is set", async () => {
    handler.markdownHandlerStatus.mockResolvedValue({ isDefault: false, currentAppName: null });
    render(<DefaultMarkdownAppSection />);
    expect(await screen.findByText(/No default app is set/)).toBeTruthy();
  });
});
