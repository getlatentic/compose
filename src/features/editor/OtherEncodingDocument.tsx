import { useCallback, type ChangeEvent, type ReactNode } from "react";
import { Button, Select, SelectItem } from "@carbon/react";

import { encodingChoices } from "../../lib/documents/textEncodings";
import type { ConvertedText } from "../../lib/ipc/textEncodingClient";
import { useConfirm } from "../dialogs/ConfirmProvider";
import { ReadOnlyText } from "./ReadOnlyText";
import { useOtherEncoding } from "./useOtherEncoding";

interface NoTextNoticeProps {
  readonly title: string;
  readonly children: ReactNode;
  readonly onTryAgain: () => void;
}

/** In place of the text of a file that has none to show. */
function NoTextNotice({ title, children, onTryAgain }: NoTextNoticeProps) {
  return (
    <div className="editor-body">
      <section className="editor-body__notice" role="alert">
        <h2 className="editor-body__notice-title">{title}</h2>
        <p>{children}</p>
        <button type="button" className="link-button" onClick={onTryAgain}>
          Try again
        </button>
      </section>
    </div>
  );
}

interface EncodingBannerProps {
  readonly text: ConvertedText;
  readonly converting: boolean;
  readonly onReadAs: (encoding: string) => void;
  readonly onConvert: (shown: ConvertedText) => void;
}

/** Says the note was converted to be shown, and offers the ways on: another encoding, or saving it as UTF-8. */
function EncodingBanner({ text, converting, onReadAs, onConvert }: EncodingBannerProps) {
  const confirm = useConfirm();
  const choose = useCallback((event: ChangeEvent<HTMLSelectElement>) => onReadAs(event.target.value), [onReadAs]);
  const convert = useCallback(async () => {
    const confirmed =
      !text.damaged ||
      (await confirm({
        title: "Convert with missing characters?",
        message: "The characters shown as � could not be read. After converting, they cannot be recovered from this file.",
        confirmLabel: "Convert anyway",
        danger: true,
      }));
    if (confirmed) onConvert(text);
  }, [confirm, onConvert, text]);
  const convertClick = useCallback(() => void convert(), [convert]);
  return (
    <section className="encoding-banner" aria-label="Text encoding">
      <p className="encoding-banner__message">
        This note isn't saved as UTF-8, so it is read-only.{" "}
        {text.damaged ? "Characters that could not be read show as �." : "Check that its letters look right, then convert it to edit it."}
      </p>
      <Select id="note-encoding" size="sm" inline labelText="Read as" value={text.encoding} disabled={converting} onChange={choose}>
        {encodingChoices(text.encoding).map(({ name, label }) => (
          <SelectItem key={name} value={name} text={label} />
        ))}
      </Select>
      <Button size="sm" disabled={converting} onClick={convertClick}>
        Convert to UTF-8
      </Button>
    </section>
  );
}

/**
 * The active file when it is not UTF-8. It has no buffer, so nothing saves
 * over it: the file changes only when the writer converts it.
 */
export function OtherEncodingDocument() {
  const { view, converting, readAs, readAgain, convert } = useOtherEncoding();
  const tryAgain = useCallback(() => void readAgain(), [readAgain]);
  switch (view.kind) {
    case "loading":
      return <div className="editor-body" aria-busy="true" />;
    case "notText":
      return (
        <NoTextNotice title="This file isn't text" onTryAgain={tryAgain}>
          Compose opens text files. This one holds something else, and Compose has not changed it.
        </NoTextNotice>
      );
    case "failed":
      return (
        <NoTextNotice title="This file could not be read" onTryAgain={tryAgain}>
          {view.error}
        </NoTextNotice>
      );
    case "shown":
      return (
        <>
          <EncodingBanner text={view.text} converting={converting} onReadAs={readAs} onConvert={convert} />
          <div className="editor-body">
            <ReadOnlyText text={view.text.content} label="Converted text" />
          </div>
        </>
      );
  }
}
