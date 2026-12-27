// The "isn't installed" notice at the chat's narrow widths, in WebKit: jsdom has
// no layout, so only a real engine shows the text running under the button.
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

import "../../styles/global.scss";
import { MessageComposer } from "./MessageComposer";

vi.mock("./ChatComposerFooter", () => ({ ChatComposerFooter: () => null }));

afterEach(cleanup);

const COMMAND = "curl -fsSL https://claude.ai/install.sh | bash";
const nothing = () => {};

function renderNotice(width: number): void {
  render(
    <section className="chat-panel" style={{ position: "relative", inlineSize: width, blockSize: 600 }}>
      <MessageComposer
        assistantReady={{ ready: false, message: "Claude Code isn't installed" }}
        installHint={{ command: COMMAND, url: "https://claude.ai" }}
        harnessName="Claude Code"
        canSend={false}
        contextItems={[]}
        missingContextPaths={new Set()}
        activeFilePath=""
        prompt=""
        runError={null}
        running={false}
        tokenLabel={null}
        workspaceId="workspace-1"
        onAddFileContext={nothing}
        onHeightChange={nothing}
        onOpenSettings={nothing}
        onPromptChange={nothing}
        onRemoveContextItem={nothing}
        onRetry={nothing}
        onSend={nothing}
        onStop={nothing}
      />
    </section>,
  );
}

it.each([220, 280, 360, 480])("keeps the command clear of the button at %i px", (width) => {
  renderNotice(width);
  const notice = screen.getByRole("status").getBoundingClientRect();
  const button = screen.getByRole("button", { name: "How to install" }).getBoundingClientRect();
  const lines = [...screen.getByText(COMMAND).getClientRects()];

  expect(lines.length).toBeGreaterThan(0);
  for (const line of lines) {
    expect(line.right).toBeLessThanOrEqual(notice.right);
    const apart = line.right <= button.left || line.bottom <= button.top || line.top >= button.bottom;
    expect(apart).toBe(true);
  }
  expect(button.right).toBeLessThanOrEqual(notice.right);
});
