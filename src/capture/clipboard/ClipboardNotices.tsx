import type { ClipboardAccess } from "../captureApi";

export function HistoryOff({ onTurnOn }: { onTurnOn: () => void }) {
  return (
    <div className="quick-note__clipboard quick-note__clipboard--off">
      <div className="quick-note__off">
        <h2>Clipboard history is off</h2>
        <p>
          Compose can keep what you copy in any app — text, links, images and files — so you can find it here, paste it
          again, or put it in a note. It stays on this Mac. What password managers copy is never kept.
        </p>
        <button type="button" className="quick-note__action quick-note__action--primary" onClick={onTurnOn}>
          Turn on clipboard history
        </button>
      </div>
    </div>
  );
}

/** Why new copies are not arriving, and where the user changes that. */
export function AccessNotice({ access, onOpenSettings }: { access: Exclude<ClipboardAccess, "allowed">; onOpenSettings: () => void }) {
  return (
    <div role="status" className="quick-note__notice">
      <p>
        {access === "denied"
          ? "macOS stops Compose from reading what other apps copy, so new copies are not kept."
          : "macOS asks before Compose reads what other apps copy, so new copies are not kept."}{" "}
        Set Compose to Allow under Paste from Other Apps.
      </p>
      <button type="button" className="quick-note__action" onClick={onOpenSettings}>
        Open Privacy &amp; Security
      </button>
    </div>
  );
}
