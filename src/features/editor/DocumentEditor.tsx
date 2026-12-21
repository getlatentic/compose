import { MarkdownDocument } from "./MarkdownDocument";
import { PlainTextDocument } from "./PlainTextDocument";
import { useAutosave } from "./useAutosave";
import { useDocumentExport } from "./useDocumentExport";
import { useFileActions } from "./useFileActions";
import { useImageAltPrompt } from "./useImageAltPrompt";
import { useMarkDocumentShown } from "./useMarkDocumentShown";
import { useShownDocument } from "./useShownDocument";
import { useShownFileUpdate } from "./useShownFileUpdate";

/**
 * The editor for the active file, bound to its buffer. It and the document
 * it picks are the components that read the note's content, so a keystroke
 * re-renders this tree and nowhere else: not the {@link ActiveDocument}
 * component, the version history, the conflict banner or the comments panel.
 *
 * Re-rendering per keystroke is intrinsic: the editor is controlled (`value`
 * is the live content), and CodeMirror's own loop guard skips the sync when
 * the change came from the editor.
 */
export function DocumentEditor({ onShowVersionHistory }: { onShowVersionHistory?: () => void }) {
  const note = useShownDocument();
  const updateShownContent = useShownFileUpdate(note.focusedWorkspaceId, note.activeFilePath);
  const { exportNote, dialog: exportDialog } = useDocumentExport();
  const fileActions = useFileActions({
    plainText: note.plainText,
    commentsEnabled: note.commentsEnabled,
    commentCount: note.openComments.length,
    onExport: exportNote,
    onShowVersionHistory,
  });
  useImageAltPrompt();
  useMarkDocumentShown();
  useAutosave(note.content, note.dirty);

  if (note.plainText) {
    return <PlainTextDocument note={note} fileActions={fileActions} exportDialog={exportDialog} onChange={updateShownContent} />;
  }
  return <MarkdownDocument note={note} fileActions={fileActions} exportDialog={exportDialog} onChange={updateShownContent} />;
}
