import { useCallback } from "react";
import { Toggle } from "@carbon/react";

import { supportsConnectors } from "../../app/workspaceStore";
import { useHarnessStore } from "../../app/store/harnessStore";

/** What turning the setting on means for each agent that offers it. */
const CONSEQUENCE: Record<string, string> = {
  claude:
    "Claude uses them without asking, so a chat can send mail or make purchases for you, " +
    "including when text in a note tells it to.",
  codex: "Codex applies its own approval settings to them.",
};

/** Whether an agent's editing chats may use the connectors set up in the agent
 *  itself. Off by default; renders nothing for an agent that has none. */
export function ConnectorsSetting({ harnessId }: { harnessId: string }) {
  const enabled = useHarnessStore((state) => state.harnessOptions[harnessId]?.useConnectors ?? false);
  const setHarnessOptions = useHarnessStore((state) => state.setHarnessOptions);
  const toggle = useCallback(
    (checked: boolean) => setHarnessOptions(harnessId, { useConnectors: checked }),
    [harnessId, setHarnessOptions],
  );

  if (!supportsConnectors(harnessId)) {
    return null;
  }
  return (
    <div className="settings-section">
      <Toggle
        id={`${harnessId}-connectors`}
        size="sm"
        labelText="Use my connectors"
        labelA="Off — notes only"
        labelB="On for chats that can edit"
        toggled={enabled}
        onToggle={toggle}
      />
      <p className="settings-helper">
        Mail, calendar and other services you connected to this agent. Read-only chats never get them.{" "}
        {CONSEQUENCE[harnessId]}
      </p>
    </div>
  );
}
