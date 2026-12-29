import { useEffect, useState } from "react";

import type { WorkspaceRecord } from "../../lib/ipc/workspaceClient";
import { foldersElsewhere } from "../../lib/ipc/windowsClient";

/**
 * The ids of the folders other windows show. Read again when `folders` changes,
 * as it does when a window goes to another folder, and when the user comes back
 * to this window, as they do after closing one.
 */
export function useFoldersElsewhere(folders: WorkspaceRecord[]): string[] {
  const [elsewhere, setElsewhere] = useState<string[]>([]);

  useEffect(
    function readWhatOtherWindowsShow() {
      let isCurrent = true;
      const read = () => {
        foldersElsewhere()
          .then((ids) => {
            if (isCurrent) setElsewhere(ids);
          })
          .catch((error: unknown) => console.error("Failed to read what the other windows show:", error));
      };
      read();
      window.addEventListener("focus", read);
      return function stopReading() {
        isCurrent = false;
        window.removeEventListener("focus", read);
      };
    },
    [folders],
  );

  return elsewhere;
}
