import { useCallback } from "react";

import { writeBinaryFile } from "../../lib/ipc/filesClient";
import { showToast } from "../toast/toastStore";
import { imageWritePath } from "./imagePaths";

/**
 * Save a pasted or dropped image beside the note, in its workspace. An
 * external file has no workspace to hold it: the write would land in the
 * open workspace and the inserted link would point nowhere.
 */
export function useSaveImageBytes(workspaceId: string | null, filePath: string, enabled: boolean) {
  return useCallback(
    async (relativePath: string, bytes: Uint8Array) => {
      if (!enabled) {
        showToast({ kind: "error", title: "Not available", message: "Images can't be inserted into external files yet." });
        throw new Error("image insert unavailable for external files");
      }
      await writeBinaryFile(workspaceId ?? "preview", imageWritePath(filePath, relativePath), bytes);
    },
    [workspaceId, filePath, enabled],
  );
}
