import { useCallback, useState } from "react";

/** Clearing the history asks first: whether the question is showing, and its three answers. */
export function useClearConfirmation(clearHistory: () => Promise<void>) {
  const [confirming, setConfirming] = useState(false);
  const ask = useCallback(() => setConfirming(true), []);
  const keep = useCallback(() => setConfirming(false), []);
  const clear = useCallback(() => {
    setConfirming(false);
    void clearHistory();
  }, [clearHistory]);
  return { confirming, ask, clear, keep };
}
