import { describe, expect, it } from "vitest";

import type { ConversationSummary } from "../../lib/ipc/conversationsClient";
import { chatList, conversationDateGroup, relativeTime } from "./conversationView";

function summary(overrides: Partial<ConversationSummary>): ConversationSummary {
  return {
    conversationId: overrides.conversationId ?? `c-${overrides.title ?? "x"}`,
    title: "Untitled",
    harnessId: "bob",
    createdAt: 0,
    updatedAt: 0,
    messageCount: 1,
    preview: "",
    archived: false,
    contextFiles: [],
    ...overrides,
  };
}

const NOON = new Date(2026, 5, 9, 12, 0, 0).getTime();

describe("conversationDateGroup", () => {
  it("buckets by local calendar day", () => {
    expect(conversationDateGroup(NOON, NOON)).toBe("Today");
    expect(conversationDateGroup(new Date(2026, 5, 8, 15).getTime(), NOON)).toBe("Yesterday");
    expect(conversationDateGroup(new Date(2026, 5, 5, 9).getTime(), NOON)).toBe("Last 7 days");
    expect(conversationDateGroup(new Date(2026, 5, 1, 9).getTime(), NOON)).toBe("Older");
  });
});

describe("relativeTime", () => {
  it("renders compact 'ago' labels with a date fallback", () => {
    expect(relativeTime(NOON, NOON)).toBe("just now");
    expect(relativeTime(NOON - 5 * 60_000, NOON)).toBe("5m ago");
    expect(relativeTime(NOON - 3 * 3_600_000, NOON)).toBe("3h ago");
    expect(relativeTime(NOON - 2 * 86_400_000, NOON)).toBe("2d ago");
    expect(relativeTime(NOON - 3 * 7 * 86_400_000, NOON)).toBe("3w ago");
    // Past ~5 weeks it falls back to a short date, not a "w ago" label.
    expect(relativeTime(NOON - 60 * 86_400_000, NOON)).not.toContain("ago");
  });
});

describe("the list of the Chat tab", () => {
  const conversations = {
    thesis: [
      summary({ conversationId: "t-new", updatedAt: NOON }),
      summary({ conversationId: "t-old", updatedAt: new Date(2026, 5, 1).getTime() }),
      summary({ conversationId: "t-empty", updatedAt: NOON, messageCount: 0 }),
      summary({ conversationId: "t-aside", updatedAt: NOON, archived: true }),
    ],
    reading: [summary({ conversationId: "r", updatedAt: NOON - 60_000 }), summary({ conversationId: "r-yesterday", updatedAt: NOON - 86_400_000 })],
    elsewhere: [summary({ conversationId: "e", updatedAt: NOON })],
  };
  const thesis = { id: "thesis", name: "Thesis" };
  const shown = (...folders: { id: string; name: string }[]) => {
    const { sections, archived } = chatList(folders, conversations, NOON);
    const say = (chats: readonly { conversation: ConversationSummary; folderName?: string }[]) =>
      chats.map(({ conversation, folderName }) => (folderName ? `${conversation.conversationId} in ${folderName}` : conversation.conversationId));
    return { sections: sections.map(({ group, chats }) => [group, ...say(chats)]), archived: say(archived) };
  };

  it("has the conversations of one folder by date, and those put aside apart", () => {
    expect(shown(thesis)).toEqual({ sections: [["Today", "t-new"], ["Older", "t-old"]], archived: ["t-aside"] });
  });

  it("mixes those of several folders, newest first, and names the folder of each", () => {
    expect(shown({ id: "reading", name: "Reading" }, thesis)).toEqual({
      sections: [
        ["Today", "t-new in Thesis", "r in Reading"],
        ["Yesterday", "r-yesterday in Reading"],
        ["Older", "t-old in Thesis"],
      ],
      archived: ["t-aside in Thesis"],
    });
  });
});
