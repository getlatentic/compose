import { MarkdownDocument } from "./MarkdownDocument";
import { PlainTextDocument } from "./PlainTextDocument";
import { useDocumentExport } from "./useDocumentExport";
import { useFileActions } from "./useFileActions";
import { useImageAltPrompt } from "./useImageAltPrompt";
import { useMarkDocumentShown } from "./useMarkDocumentShown";
import { usePaintedFileTyping } from "./usePaintedFileTyping";
import { useShownDocument } from "./useShownDocument";

/**
 * The editor for the active file. What is typed goes to the note's live copy
 * and re-renders nothing here: whatever shows the text, such as the word count,
 * reads it from the store.
 */
export function DocumentEditor({ onShowVersionHistory }: { onShowVersionHistory?: () => void }) {
  const note = useShownDocument();
  const typeInPainted = usePaintedFileTyping(note.focusedWorkspaceId, note.activeFilePath);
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

  if (note.plainText) {
    return <PlainTextDocument note={note} fileActions={fileActions} exportDialog={exportDialog} onChange={typeInPainted} />;
  }
  return <MarkdownDocument note={note} fileActions={fileActions} exportDialog={exportDialog} onChange={typeInPainted} />;
}
