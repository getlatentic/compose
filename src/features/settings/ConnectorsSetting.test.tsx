// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../lib/ipc/customAgentsClient", () => ({
  harnessRemoveCustom: vi.fn(),
  harnessModelManagement: vi.fn(async () => null),
}));

import { useHarnessStore } from "../../app/store/harnessStore";
import { ConnectorsSetting } from "./ConnectorsSetting";

describe("Use my connectors", () => {
  beforeEach(() => useHarnessStore.setState({ harnessOptions: {} }));
  afterEach(cleanup);

  it("is off until the user turns it on, for that agent only", () => {
    render(<ConnectorsSetting harnessId="claude" />);
    const toggle = screen.getByRole("switch");
    expect(toggle.getAttribute("aria-checked")).toBe("false");

    fireEvent.click(toggle);

    expect(useHarnessStore.getState().harnessOptions.claude?.useConnectors).toBe(true);
    expect(useHarnessStore.getState().harnessOptions.codex).toBeUndefined();
  });

  it("says that Claude uses them without asking", () => {
    render(<ConnectorsSetting harnessId="claude" />);
    expect(screen.getByText(/without asking/)).toBeTruthy();
  });

  it("is not offered for an agent that has no connectors of its own", () => {
    const { container } = render(<ConnectorsSetting harnessId="ollama" />);
    expect(container.innerHTML).toBe("");
  });
});
