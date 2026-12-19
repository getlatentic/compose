import { useEffect, useState } from "react";

import type { CaptureApi, ClipboardSummary } from "../captureApi";
import { DocumentIcon, TextIcon, WebLinkIcon } from "../icons";

export function ClipIcon({ api, item }: { api: CaptureApi; item: ClipboardSummary }) {
  switch (item.kind) {
    case "image":
      return <ClipThumbnail api={api} id={item.id} />;
    case "link":
      return <WebLinkIcon />;
    case "files":
      return <DocumentIcon />;
    case "text":
      return <TextIcon />;
  }
}

/** Thumbnails already fetched, by entry: an entry's image never changes. */
const thumbnails = new Map<string, string>();
const MOST_THUMBNAILS = 60;

function ClipThumbnail({ api, id }: { api: CaptureApi; id: string }) {
  const [src, setSrc] = useState(() => thumbnails.get(id) ?? null);
  useEffect(() => {
    if (thumbnails.has(id)) return;
    let cancelled = false;
    api.clipboard.entry(id).then(
      (entry) => {
        if (!entry?.imageDataUrl || cancelled) return;
        if (thumbnails.size >= MOST_THUMBNAILS) thumbnails.delete(thumbnails.keys().next().value as string);
        thumbnails.set(id, entry.imageDataUrl);
        setSrc(entry.imageDataUrl);
      },
      () => undefined,
    );
    return () => {
      cancelled = true;
    };
  }, [api, id]);
  return src ? <img className="quick-note__thumbnail" src={src} alt="" /> : <DocumentIcon />;
}
