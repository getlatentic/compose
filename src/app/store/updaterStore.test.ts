// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";

const steps: string[] = [];
vi.mock("../../lib/ipc/updater", () => ({
  checkForUpdate: vi.fn(),
  relaunchApp: vi.fn(async () => void steps.push("relaunch")),
}));
vi.mock("../saveEverything", () => ({
  saveEverything: vi.fn(async () => {
    await Promise.resolve();
    steps.push("save");
  }),
}));

const { useUpdaterStore } = await import("./updaterStore");

describe("updating", () => {
  it("saves every note after installing and before relaunching", async () => {
    const update = { version: "9.9.9", notes: null, install: async () => void steps.push("install") };
    useUpdaterStore.setState({ status: { phase: "available", update: update as never } });
    await useUpdaterStore.getState().downloadAndRestart();
    expect(steps).toEqual(["install", "save", "relaunch"]);
  });
});
