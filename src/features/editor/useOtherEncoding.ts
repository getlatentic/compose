import { useCallback, useEffect, useMemo, useState } from "react";

import { selectFocusedWorkspace } from "../../app/store/activeWorkspace";
import { errorMessage } from "../../app/store/internals";
import { selectActiveRefusals } from "../../app/store/notUtf8";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { FileConflictError, FileNotUtf8Error } from "../../lib/ipc/filesClient";
import { convertToUtf8, readOtherEncoding, type ConvertedText, type TextFile } from "../../lib/ipc/textEncodingClient";
import { showErrorToast } from "../toast/toastStore";

export type OtherEncodingView =
  | { readonly kind: "loading" }
  | { readonly kind: "notText" }
  | { readonly kind: "failed"; readonly error: string }
  | { readonly kind: "shown"; readonly text: ConvertedText };

/** An encoding the writer picked, for the file as it was refused that time. */
interface Choice {
  readonly encoding: string;
  readonly refusals: number;
}

function useActiveTextFile(): TextFile {
  const workspaceId = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.id ?? "");
  const loose = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.kind === "loose");
  const path = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.activeFilePath ?? "");
  return useMemo(
    () => (loose ? { kind: "external", path } : { kind: "workspace", workspaceId, relativePath: path }),
    [loose, workspaceId, path],
  );
}

/**
 * The active file read as an encoding other than UTF-8, and saving it as
 * UTF-8. Opening it as UTF-8 again either shows the note or is refused, and a
 * refusal reads what is on disk now.
 */
export function useOtherEncoding() {
  const file = useActiveTextFile();
  const openAsUtf8 = useWorkspaceStore((state) => state.ensureActiveBuffer);
  const rebuildIndex = useWorkspaceStore((state) => state.rebuildWorkspaceIndex);
  const refusals = useWorkspaceStore(selectActiveRefusals);
  const [choice, setChoice] = useState<Choice | null>(null);
  // A choice was made for the text then on disk; after a new refusal the likeliest encoding is found again.
  const chosen = choice?.refusals === refusals ? choice : null;
  const [view, setView] = useState<OtherEncodingView>({ kind: "loading" });
  const [converting, setConverting] = useState(false);

  useEffect(() => {
    let current = true;
    readOtherEncoding(file, chosen?.encoding ?? null).then(
      (text) => {
        if (current) setView({ kind: "shown", text });
      },
      (error: unknown) => {
        if (!current) return;
        if (chosen && error instanceof FileNotUtf8Error) {
          showErrorToast(`The file cannot be read as ${chosen.encoding}.`);
          return;
        }
        setView(error instanceof FileNotUtf8Error ? { kind: "notText" } : { kind: "failed", error: errorMessage(error, "Could not open file") });
      },
    );
    return () => {
      current = false;
    };
  }, [file, chosen, refusals]);

  const readAs = useCallback((encoding: string) => setChoice({ encoding, refusals }), [refusals]);

  const convert = useCallback(
    async (shown: ConvertedText) => {
      setConverting(true);
      try {
        await convertToUtf8(file, shown);
        await openAsUtf8();
        if (file.kind === "workspace") void rebuildIndex(file.workspaceId);
      } catch (error) {
        if (error instanceof FileConflictError) {
          showErrorToast("The file changed on disk. Check it again before converting.");
          await openAsUtf8();
        } else {
          showErrorToast(errorMessage(error, "Could not convert the file"));
        }
      } finally {
        setConverting(false);
      }
    },
    [file, openAsUtf8, rebuildIndex],
  );

  return { view, converting, readAs, readAgain: openAsUtf8, convert };
}
