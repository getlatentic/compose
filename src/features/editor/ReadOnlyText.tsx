import { useLayoutEffect, useRef } from "react";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { editorBaseTheme } from "@latentic/live-markdown";

/** Text to read and copy. Only the lines on screen are drawn, however long it is. */
export function ReadOnlyText({ text, label }: { readonly text: string; readonly label: string }) {
  const hostRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (!hostRef.current) return;
    const view = new EditorView({
      parent: hostRef.current,
      state: EditorState.create({
        doc: text,
        extensions: [
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          EditorView.contentAttributes.of({ "aria-label": label, "aria-readonly": "true", tabindex: "0" }),
          EditorView.lineWrapping,
          editorBaseTheme,
        ],
      }),
    });
    return () => view.destroy();
  }, [text, label]);
  return (
    <div className="tiptap-editor cm-editor-host plain-text-editor">
      <div className="tiptap-editor__scroll cm-editor-host__scroll" ref={hostRef} />
    </div>
  );
}
