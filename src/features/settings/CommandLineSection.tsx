import { useCallback, useEffect, useState } from "react";
import { Button } from "@carbon/react";

import {
  cliCommandStatus,
  installCliCommand,
  removeCliCommand,
  type CliCommandStatus,
} from "../../lib/ipc/cliCommandClient";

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
      <p className="settings-helper">
        {status.path
          ? `Installed at ${status.path}. Type compose help in a terminal to see what it does.`
          : "Read, search, create and export notes from a terminal. macOS may ask for your password."}
      </p>
      <div className="settings-actions">
        <Button size="sm" kind="tertiary" onClick={status.path ? remove : install}>
          {status.path ? "Remove" : "Install compose command"}
        </Button>
      </div>
      {error ? <p className="settings-helper settings-helper--error">{error}</p> : null}
    </div>
  );
}
