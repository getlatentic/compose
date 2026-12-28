// @vitest-environment jsdom
import { render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

type CloseRequest = (event: { preventDefault(): void }) => Promise<void>;
const app = vi.hoisted(() => ({
  close: null as CloseRequest | null,
  destroy: vi.fn(async () => {}),
  saveEverything: vi.fn(() => new Promise<void>(() => {})),
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    destroy: app.destroy,
    onCloseRequested: async (handler: CloseRequest) => {
      app.close = handler;
      return () => {};
    },
  }),
}));
vi.mock("../lib/runtime/desktopRuntime", () => ({ isTauriRuntime: () => true }));
vi.mock("../lib/ipc/quitClient", () => ({ saveBeforeQuit: async () => () => {} }));
vi.mock("./saveEverything", () => ({ saveEverything: app.saveEverything }));
import { useSaveOnExit } from "./useSaveOnExit";

function App() {
  useSaveOnExit();
  return null;
}

function clickClose() {
  const preventDefault = vi.fn();
  void app.close?.({ preventDefault });
  return preventDefault;
}

beforeEach(() => {
  vi.useFakeTimers();
  app.destroy.mockClear();
  render(<App />);
});
afterEach(() => vi.useRealTimers());

it("a second click on Close waits for the save too", () => {
  clickClose();
  expect(clickClose()).toHaveBeenCalled();
  expect(app.destroy).not.toHaveBeenCalled();
});

it("a save that never ends does not keep the window open", async () => {
  clickClose();
  await vi.advanceTimersByTimeAsync(5000);
  expect(app.destroy).toHaveBeenCalledOnce();
});
