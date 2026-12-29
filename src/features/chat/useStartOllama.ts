import { useCallback, useState } from "react";

import { useHarnessStore } from "../../app/store/harnessStore";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { startOllama } from "../../lib/ipc/harnessModelsClient";

/** How long the server gets to accept connections before it is asked. */
const SERVER_START_MS = 2000;

/** Ollama is a local app that may just be stopped: starting it boots its server. */
export function useStartOllama() {
  const reloadReadiness = useHarnessStore((state) => state.reloadSelectedHarnessReadiness);
  const dismissRunError = useWorkspaceStore((state) => state.dismissChatRunError);
  const [isStarting, setIsStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const start = useCallback(async () => {
    setIsStarting(true);
    setError(null);
    try {
      await startOllama();
      await new Promise((resolve) => setTimeout(resolve, SERVER_START_MS));
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : "Couldn't start Ollama.");
    } finally {
      setIsStarting(false);
      void reloadReadiness();
      dismissRunError();
    }
  }, [reloadReadiness, dismissRunError]);
  return { start, isStarting, error };
}
