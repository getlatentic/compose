import { useMemo } from "react";

import type { TextFile } from "../lib/ipc/textEncodingClient";
import { selectFocusedWorkspace } from "./store/activeWorkspace";
import { useWorkspaceStore } from "./workspaceStore";

/** The active file, as the backend finds it. */
export function useActiveTextFile(): TextFile {
  const workspaceId = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.id ?? "");
  const isLoose = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.kind === "loose");
  const path = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.activeFilePath ?? "");
  return useMemo(
    () => (isLoose ? { kind: "external", path } : { kind: "workspace", workspaceId, relativePath: path }),
    [isLoose, workspaceId, path],
  );
}
