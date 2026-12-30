import { Checkmark, Close } from "@carbon/react/icons";

import type { WorkspaceDocumentSuggestion } from "../../app/workspace/types";
import { ChangePreview } from "../diff/ChangePreview";
import { ChangedFile } from "./ChangedFile";

/**
 * The previewable changes attached to an assistant message, awaiting the
 * user's approval. Two sources feed one list: bob's byte-range `replace`
 * edits, and the whole-file `create` / `rewrite` / `delete` changes a
 * write-capable harness (Claude / Codex) made in its review sandbox. Accept /
 * reject route back through the workspace store.
 */
export function SuggestionList({
  onAccept,
  onOpenDocument,
  onReject,
  suggestions,
}: {
  onAccept: (suggestionId: string) => void;
  onOpenDocument: (path: string, workspaceId?: string) => void;
  onReject: (suggestionId: string) => void;
  suggestions: WorkspaceDocumentSuggestion[];
}) {
  return (
    <div className="suggestion-list" aria-label="Suggested changes">
      {suggestions.map((suggestion) => (
        <article className="suggestion" key={suggestion.id}>
          <header className="suggestion__header">
            <div>
              <div className="suggestion__title">{suggestion.title}</div>
              <ChangedFile
                className="suggestion__path"
                filePath={suggestion.filePath}
                onOpen={onOpenDocument}
                workspaceId={suggestion.workspaceId}
              />
            </div>
            <span
              className={`suggestion__status suggestion__status--${suggestion.status}`}
            >
              {suggestion.status}
            </span>
          </header>

          <SuggestionPreview suggestion={suggestion} />

          {isStale(suggestion) ? (
            <div className="suggestion__stale" role="alert">
              This file was changed or moved on your computer since the assistant read it.{" "}
              {suggestion.kind === "delete"
                ? "Accepting will delete it as it is now."
                : "Accepting will put the assistant’s version here."}
            </div>
          ) : null}

          {suggestion.statusMessage ? (
            <div className="suggestion__message">{suggestion.statusMessage}</div>
          ) : null}

          <div className="suggestion__actions">
            <button
              type="button"
              className="suggestion__action suggestion__action--accept"
              disabled={suggestion.status !== "pending"}
              onClick={() => onAccept(suggestion.id)}
            >
              <Checkmark size={16} />
              <span>Accept</span>
            </button>
            <button
              type="button"
              className="suggestion__action"
              disabled={suggestion.status !== "pending"}
              onClick={() => onReject(suggestion.id)}
            >
              <Close size={16} />
              <span>Reject</span>
            </button>
          </div>
        </article>
      ))}
    </div>
  );
}

/** Only whole-file changes can go stale against a concurrent user edit. */
function isStale(suggestion: WorkspaceDocumentSuggestion): boolean {
  return suggestion.kind !== "replace" && suggestion.status === "pending" && suggestion.stale === true;
}

/** The change preview as a collapsible unified diff, shaped to the kind. */
function SuggestionPreview({ suggestion }: { suggestion: WorkspaceDocumentSuggestion }) {
  switch (suggestion.kind) {
    case "replace":
      return (
        <ChangePreview
          before={suggestion.originalText}
          after={suggestion.replacement}
          previewOmitted={false}
          omittedLabel=""
          omittedSize={0}
        />
      );
    case "rewrite":
      return (
        <ChangePreview
          before={suggestion.originalText ?? ""}
          after={suggestion.newText ?? ""}
          previewOmitted={suggestion.previewOmitted}
          omittedLabel="Updated file"
          omittedSize={suggestion.newSize}
        />
      );
    case "create":
      return (
        <ChangePreview
          before=""
          after={suggestion.newText ?? ""}
          previewOmitted={suggestion.previewOmitted}
          omittedLabel="New file"
          omittedSize={suggestion.newSize}
        />
      );
    case "delete":
      return (
        <ChangePreview
          before={suggestion.originalText ?? ""}
          after=""
          previewOmitted={suggestion.previewOmitted}
          omittedLabel="File to delete"
          omittedSize={suggestion.originalSize}
        />
      );
  }
}
