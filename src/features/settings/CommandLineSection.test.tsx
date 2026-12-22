// @vitest-environment jsdom
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const cli = vi.hoisted(() => ({ cliCommandStatus: vi.fn(), installCliCommand: vi.fn(), removeCliCommand: vi.fn() }));
vi.mock("../../lib/ipc/cliCommandClient", () => cli);

import { CommandLineSection } from "./CommandLineSection";

describe("the command line setting", () => {
  beforeEach(() => vi.clearAllMocks());

  it("installs the command, says where it is, and takes it away again", async () => {
    cli.cliCommandStatus.mockResolvedValue({ path: null });
    cli.installCliCommand.mockResolvedValue({ path: "/usr/local/bin/compose" });
    cli.removeCliCommand.mockResolvedValue({ path: null });
    render(<CommandLineSection />);

    fireEvent.click(await screen.findByRole("button", { name: "Install compose command" }));
    expect(await screen.findByText(/\/usr\/local\/bin\/compose/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(await screen.findByRole("button", { name: "Install compose command" })).toBeTruthy();
  });

  it("says why an install did not happen", async () => {
    cli.cliCommandStatus.mockResolvedValue({ path: null });
    cli.installCliCommand.mockRejectedValue("not allowed: User canceled.");
    render(<CommandLineSection />);
    fireEvent.click(await screen.findByRole("button", { name: "Install compose command" }));
    expect(await screen.findByText("not allowed: User canceled.")).toBeTruthy();
  });

  it("is left out of a copy that cannot install it", async () => {
    cli.cliCommandStatus.mockResolvedValue(null);
    const { container } = render(<CommandLineSection />);
    await Promise.resolve();
    expect(container.textContent).toBe("");
  });
});
