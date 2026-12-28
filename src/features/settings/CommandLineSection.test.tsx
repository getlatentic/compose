// @vitest-environment jsdom
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const cli = vi.hoisted(() => ({ cliCommandStatus: vi.fn(), installCliCommand: vi.fn(), removeCliCommand: vi.fn() }));
vi.mock("../../lib/ipc/cliCommandClient", () => cli);

import { CommandLineSection } from "./CommandLineSection";

describe("the command line setting", () => {
  beforeEach(() => vi.clearAllMocks());

  it("installs the command, says where it is, and takes it away again", async () => {
    cli.cliCommandStatus.mockResolvedValue({ path: null, setup: null });
    cli.installCliCommand.mockResolvedValue({ path: "/usr/local/bin/compose", setup: { kind: "ready" } });
    cli.removeCliCommand.mockResolvedValue({ path: null, setup: null });
    render(<CommandLineSection />);

    fireEvent.click(await screen.findByRole("button", { name: "Install compose command" }));
    expect(await screen.findByText(/\/usr\/local\/bin\/compose/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(await screen.findByRole("button", { name: "Install compose command" })).toBeTruthy();
  });

  it.each([
    [{ kind: "ready" }, /Type compose help/],
    [{ kind: "added", file: "/Users/me/.zshrc" }, /new terminal window.*\/Users\/me\/\.zshrc/],
    [{ kind: "byHand", folder: "/Users/me/.local/bin" }, /add \/Users\/me\/\.local\/bin to your shell’s PATH/],
  ])("says what is left to do after an install: %o", async (setup, expected) => {
    cli.cliCommandStatus.mockResolvedValue({ path: null, setup: null });
    cli.installCliCommand.mockResolvedValue({ path: "/Users/me/.local/bin/compose", setup });
    render(<CommandLineSection />);
    fireEvent.click(await screen.findByRole("button", { name: "Install compose command" }));
    expect(await screen.findByText(expected)).toBeTruthy();
  });

  it("says why an install did not happen", async () => {
    cli.cliCommandStatus.mockResolvedValue({ path: null, setup: null });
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
