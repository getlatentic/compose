// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

const calls: string[] = [];
let askToSave: () => Promise<void> = async () => {};

vi.mock("../runtime/desktopRuntime", () => ({ isTauriRuntime: () => true }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async (command: string) => void calls.push(command)) }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    listen: vi.fn(async (event: string, callback: () => Promise<void>) => {
      calls.push(`listen ${event}`);
      askToSave = callback;
      return () => {};
    }),
  }),
}));

const { saveBeforeQuit } = await import("./quitClient");

beforeEach(() => void calls.splice(0));

describe("quitting", () => {
  it("is asked to wait only once the window can hear it", async () => {
    await saveBeforeQuit(async () => {});
    expect(calls).toEqual(["listen save-before-quit", "quit_waits_for_window"]);
  });

  it("goes on after the window has saved, not before", async () => {
    let finishSaving = () => {};
    await saveBeforeQuit(() => new Promise<void>((resolve) => (finishSaving = resolve)));
    const answered = askToSave();
    await Promise.resolve();
    expect(calls).not.toContain("quit_saved");
    finishSaving();
    await answered;
    expect(calls).toContain("quit_saved");
  });

  it("goes on when saving fails", async () => {
    await saveBeforeQuit(() => Promise.reject(new Error("disk full")));
    await expect(askToSave()).rejects.toThrow("disk full");
    expect(calls).toContain("quit_saved");
  });
});
