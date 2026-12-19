import { useEffect } from "react";

import { markBoot } from "../../lib/perf";
import { markDocumentSurfaceMounted } from "./documentSurface";

/** The boot profile's last phase: the note is on screen, and the launch was holding the window for it. */
export function useMarkDocumentShown() {
  useEffect(() => {
    markBoot("doc");
    markDocumentSurfaceMounted();
  }, []);
}
