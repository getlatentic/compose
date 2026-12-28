import { useCallback, useEffect, useState } from "react";
import { Button } from "@carbon/react";

import {
  cliCommandStatus,
  installCliCommand,
  removeCliCommand,
  type CliCommandStatus,
} from "../../lib/ipc/cliCommandClient";

function helpText({ path, setup }: CliCommandStatus): string {
  if (path === null) {
    return (
      "Read, search, create and export notes from a terminal. " +
      "If your terminal does not look in ~/.local/bin, Compose adds it to your shell’s startup file, such as ~/.zshrc."
    );
  }
  const installed = `Installed at ${path}.`;
  switch (setup?.kind) {
    case "added":
      return `${installed} Open a new terminal window to use it: Compose added a line to ${setup.file}.`;
    case "byHand":
      return `${installed} To use it, add ${setup.folder} to your shell’s PATH.`;
    default:
      return `${installed} Type compose help in a terminal to see what it does.`;
  }
}

/** `compose` in a terminal: a link to the app's program on the PATH. */
export function CommandLineSection() {
  const [status, setStatus] = useState<CliCommandStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    cliCommandStatus().then(setStatus, () => setStatus(null));
  }, []);

  const change = useCallback((action: () => Promise<CliCommandStatus | null>) => {
    setError(null);
    action().then(setStatus, (caught: unknown) => setError(String(caught)));
  }, []);
  const install = useCallback(() => change(installCliCommand), [change]);
  const remove = useCallback(() => change(removeCliCommand), [change]);

  if (status === null) return null;

  return (
    <div className="settings-section">
      <h3>Command line</h3>
      <p className="settings-helper">{helpText(status)}</p>
      <div className="settings-actions">
        <Button size="sm" kind="tertiary" onClick={status.path ? remove : install}>
          {status.path ? "Remove" : "Install compose command"}
        </Button>
      </div>
      {error ? <p className="settings-helper settings-helper--error">{error}</p> : null}
    </div>
  );
}
