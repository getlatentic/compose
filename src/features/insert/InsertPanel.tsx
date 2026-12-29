import { X } from "lucide-react";
import type { FormEvent, KeyboardEvent, ReactNode } from "react";

import type { LineOnScreen } from "./placeByLine";
import { usePlaceByLine } from "./usePlaceByLine";

interface InsertPanelProps {
  readonly title: string;
  readonly className: string;
  /** The line of the note it stands beside; none for one in the middle of the
   *  window. */
  readonly line?: LineOnScreen;
  /** Beside the title. */
  readonly choices?: ReactNode;
  readonly status: string;
  readonly isChange: boolean;
  readonly canPut: boolean;
  readonly onSubmit: (event: FormEvent) => void;
  readonly onKeyDown: (event: KeyboardEvent<HTMLFormElement>) => void;
  readonly onClose: () => void;
  readonly children: ReactNode;
}

export const INSERT_PANEL_TITLE = "insert-panel-title";

/** The panel in which something is written for the note. */
export function InsertPanel({ title, className, line, choices, status, isChange, canPut, onSubmit, onKeyDown, onClose, children }: InsertPanelProps) {
  const ref = usePlaceByLine<HTMLFormElement>(line ?? null);
  return (
    <form ref={ref} className={`insert-panel ${className}`} role="dialog" aria-labelledby={INSERT_PANEL_TITLE} onSubmit={onSubmit} onKeyDown={onKeyDown}>
      <header className="insert-panel__header">
        <h2 id={INSERT_PANEL_TITLE}>{title}</h2>
        {choices}
        <button type="button" className="insert-panel__close" aria-label="Close" onClick={onClose}>
          <X size={16} strokeWidth={1.75} aria-hidden />
        </button>
      </header>
      {children}
      <footer className="insert-panel__footer">
        <p role="status">{status}</p>
        <button type="button" className="insert-panel__button" onClick={onClose}>
          Cancel
        </button>
        <button type="submit" className="insert-panel__button insert-panel__button--main" disabled={!canPut}>
          {isChange ? "Update" : "Insert"}
        </button>
      </footer>
    </form>
  );
}
