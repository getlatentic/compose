import { createPortal } from "react-dom";

import { HtmlPreview } from "./HtmlPreview";
import { closeHtmlPanel, useHtmlPanelStore, type OpenHtmlPanel } from "./htmlPanelStore";
import { InsertPanel } from "./InsertPanel";
import { useHtmlForm } from "./useHtmlForm";

/** Where a block of HTML is written, with what it looks like beside it. */
export function HtmlPanel() {
  const open = useHtmlPanelStore((state) => state.open);
  return open ? createPortal(<HtmlForm key={open.id} panel={open} />, document.body) : null;
}

const EXAMPLE = "<details>\n  <summary>Title</summary>\n  Text that opens with a click.\n</details>";

function HtmlForm({ panel }: { readonly panel: OpenHtmlPanel }) {
  const form = useHtmlForm(panel);
  return (
    <InsertPanel title="HTML" className="html-panel" status={form.status} isChange={panel.isChange} canPut={form.canPut} onSubmit={form.submit} onKeyDown={form.pressed} onClose={closeHtmlPanel}>
      <textarea
        className="insert-panel__source"
        aria-label="HTML"
        placeholder={EXAMPLE}
        value={form.html}
        onChange={form.typed}
        autoFocus
        autoCapitalize="off"
        autoCorrect="off"
        spellCheck={false}
      />
      <HtmlPreview html={form.html} view={panel.view} />
    </InsertPanel>
  );
}
