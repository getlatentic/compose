import { useCallback, useEffect, useMemo, useState } from "react";

import { selectFocusedWorkspace } from "../../app/store/activeWorkspace";
import { errorMessage } from "../../app/store/internals";
import { useWorkspaceStore } from "../../app/workspaceStore";
import { FileConflictError, FileNotUtf8Error } from "../../lib/ipc/filesClient";
import { convertToUtf8, readOtherEncoding, type ConvertedText, type TextFile } from "../../lib/ipc/textEncodingClient";
import { showErrorToast } from "../toast/toastStore";

export type OtherEncodingView =
  | { readonly kind: "loading" }
  | { readonly kind: "notText" }
  | { readonly kind: "failed"; readonly error: string }
  | { readonly kind: "shown"; readonly text: ConvertedText };

function useActiveTextFile(): TextFile {
  const workspaceId = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.id ?? "");
  const loose = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.kind === "loose");
  const path = useWorkspaceStore((state) => selectFocusedWorkspace(state)?.activeFilePath ?? "");
  return useMemo(
    () => (loose ? { kind: "external", path } : { kind: "workspace", workspaceId, relativePath: path }),
    [loose, workspaceId, path],
  );
}

/** The active file read as an encoding other than UTF-8, and saving it as UTF-8. */
export function useOtherEncoding() {
  const file = useActiveTextFile();
  const openAsUtf8 = useWorkspaceStore((state) => state.ensureActiveBuffer);
  const rebuildIndex = useWorkspaceStore((state) => state.rebuildWorkspaceIndex);
  /** What the writer chose; null is the likeliest encoding. A new object reads the file again. */
  const [request, setRequest] = useState<{ readonly encoding: string | null }>({ encoding: null });
  const [view, setView] = useState<OtherEncodingView>({ kind: "loading" });
  const [converting, setConverting] = useState(false);

  useEffect(() => {
    let current = true;
    readOtherEncoding(file, request.encoding).then(
      (text) => {
        if (current) setView({ kind: "shown", text });
      },
      (error: unknown) => {
        if (!current) return;
        if (request.encoding !== null && error instanceof FileNotUtf8Error) {
          showErrorToast(`The file cannot be read as ${request.encoding}.`);
          return;
        }
        setView(error instanceof FileNotUtf8Error ? { kind: "notText" } : { kind: "failed", error: errorMessage(error, "Could not open file") });
      },
    );
    return () => {
      current = false;
    };
  }, [file, request]);

  const readAs = useCallback((encoding: string) => setRequest({ encoding }), []);

  const shownEncoding = view.kind === "shown" ? view.text.encoding : null;
  /** The file may be UTF-8 by now; if not, what is on disk is shown. */
  const readAgain = useCallback(async () => {
    await openAsUtf8();
    setRequest({ encoding: shownEncoding });
  }, [openAsUtf8, shownEncoding]);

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
          await readAgain();
        } else {
          showErrorToast(errorMessage(error, "Could not convert the file"));
        }
      } finally {
        setConverting(false);
      }
    },
    [file, openAsUtf8, readAgain, rebuildIndex],
  );

  return { view, converting, readAs, readAgain, convert };
}
