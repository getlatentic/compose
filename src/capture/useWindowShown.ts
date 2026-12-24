import { useEffect, useState } from "react";

import type { CaptureApi, QuickNoteView } from "./captureApi";

/**
 * The window coming on screen: each time, `show` is told which part to open,
 * and where notes will be saved is asked again. Returns that destination.
 */
export function useWindowShown(api: CaptureApi, show: (view: QuickNoteView) => void): string | null {
  const [destination, setDestination] = useState<string | null>(null);
  useEffect(() => {
    const refreshDestination = () => api.destination().then(setDestination, () => setDestination(null));
    void refreshDestination();
    let unlisten: (() => void) | null = null;
    let cancelled = false;
    api
      .onShown((shown) => {
        show(shown);
        void refreshDestination();
      })
      .then(
        (stop) => {
          if (cancelled) stop();
          else unlisten = stop;
        },
        () => undefined,
      );
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [api, show]);
  return destination;
}
