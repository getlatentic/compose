// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const ipc = vi.hoisted(() => ({ readOtherEncoding: vi.fn(), convertToUtf8: vi.fn() }));
vi.mock("../../lib/ipc/textEncodingClient", () => ipc);

import { largeFileKey } from "../../app/store/internals";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { FileNotUtf8Error } from "../../lib/workspace/fileErrors";
import { ConfirmProvider } from "../dialogs/ConfirmProvider";
import { ActiveDocument } from "./ActiveDocument";

const before = useWorkspaceStore.getState();
const ensureActiveBuffer = vi.fn(() => Promise.resolve());
const SHOWN = { content: "café", encoding: "ISO-8859-16", damaged: false, lastModifiedMs: 7 };

function showExternalFile(path: string) {
  const workspace = { ...before.workspaces[0], id: "loose", kind: "loose", activeFilePath: path, openFilePaths: [path], fileContents: {} };
  useWorkspaceStore.setState({
    workspaces: [workspace as never],
    focusedArea: "loose",
    notUtf8Files: { [largeFileKey("loose", path)]: 1 },
    ensureActiveBuffer,
  });
  render(<ActiveDocument />, { wrapper: ConfirmProvider });
}

beforeEach(() => vi.clearAllMocks());
afterEach(() => {
  cleanup();
  useWorkspaceStore.setState(before, true);
});

it("reads and converts a file outside every workspace by its own path, then opens it", async () => {
  ipc.readOtherEncoding.mockResolvedValue(SHOWN);
  ipc.convertToUtf8.mockResolvedValue({ lastModifiedMs: 8 });
  showExternalFile("/docs/old.md");
  const convert = await screen.findByRole("button", { name: "Convert to UTF-8" });
  const file = { kind: "external", path: "/docs/old.md" };
  expect(ipc.readOtherEncoding).toHaveBeenCalledWith(file, null);
  expect(ipc.convertToUtf8).not.toHaveBeenCalled();

  ensureActiveBuffer.mockClear();
  fireEvent.click(convert);
  await waitFor(() => expect(ensureActiveBuffer).toHaveBeenCalledOnce());
  expect(ipc.convertToUtf8).toHaveBeenCalledWith(file, SHOWN);
});

it("offers the encoding in use even when it is not a common one", async () => {
  ipc.readOtherEncoding.mockResolvedValue(SHOWN);
  showExternalFile("/docs/old.md");
  expect((await screen.findByLabelText<HTMLSelectElement>("Read as")).value).toBe("ISO-8859-16");
});

it("a file that is not text is read again on request", async () => {
  ipc.readOtherEncoding.mockRejectedValue(new FileNotUtf8Error());
  showExternalFile("/docs/image.md");
  const tryAgain = await screen.findByRole("button", { name: "Try again" });
  ensureActiveBuffer.mockClear();
  fireEvent.click(tryAgain);
  expect(ensureActiveBuffer).toHaveBeenCalledOnce();
  useWorkspaceStore.setState({ notUtf8Files: { [largeFileKey("loose", "/docs/image.md")]: 2 } });
  await waitFor(() => expect(ipc.readOtherEncoding).toHaveBeenCalledTimes(2));
});
