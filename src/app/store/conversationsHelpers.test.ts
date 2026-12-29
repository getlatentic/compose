import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ConversationSnapshot } from "../../lib/ipc/conversationsClient";
import { hydrateChatThread } from "../workspace/chatPersistence";
import { createWorkspaceFromPath } from "../workspace/workspaces";
import type { WorkspaceChatThread } from "../workspace/types";
import { chatFound, isChatRead, leaveChatNotShown } from "./conversationsHelpers";
import type { WorkspaceState } from "./types";

const { leave } = vi.hoisted(() => ({ leave: vi.fn(async () => {}) }));
vi.mock("../../lib/ipc/conversationsClient", () => ({ leaveConversation: leave, loadActiveConversation: vi.fn() }));

const empty = createWorkspaceFromPath("/notes").chatThread;

const saved = (conversationId: string, ...ids: string[]): ConversationSnapshot =>
  ({ conversationId, messages: ids.map((messageId, createdAt) => ({ messageId, role: "user", content: messageId, createdAt })) }) as ConversationSnapshot;

const talk = hydrateChatThread(empty, saved("talk", "m1"));
const running: WorkspaceChatThread = { ...talk, runState: "streaming" };

describe("the chat of a folder shown again", () => {
  it("stays as it is when nothing was said in it elsewhere", () => {
    expect(chatFound(talk, saved("talk", "m1"))).toBe(talk);
  });

  it("has what another window went on to say", () => {
    expect(chatFound(talk, saved("talk", "m1", "m2")).messages.map(({ id }) => id)).toEqual(["m1", "m2"]);
  });

  it("is a new one when another window has the one it had", () => {
    expect(chatFound(talk, null)).toMatchObject({ conversationId: null, messages: [] });
  });

  it("is not read over a reply under way", () => {
    expect(isChatRead(running)).toBe(false);
    expect(chatFound(running, saved("talk", "m1", "m2"))).toBe(running);
  });
});

describe("the chat of a folder no longer shown", () => {
  beforeEach(() => leave.mockClear());

  const showing = (activeWorkspaceId: string, chatThread: WorkspaceChatThread) => () =>
    ({ activeWorkspaceId, workspaces: [{ ...createWorkspaceFromPath("/notes"), id: "notes", chatThread }] }) as unknown as WorkspaceState;

  it("is free for another window", () => {
    leaveChatNotShown(showing("thesis", talk), "notes");
    expect(leave).toHaveBeenCalledWith("notes");
  });

  it("stays while its reply is written, or its folder is shown", () => {
    leaveChatNotShown(showing("thesis", running), "notes");
    leaveChatNotShown(showing("notes", talk), "notes");
    expect(leave).not.toHaveBeenCalled();
  });
});
