import { useCallback } from "react";

import type { ClipboardHistoryState } from "./useClipboardHistory";

/** The buttons that change the history itself: on, off, and the macOS setting that lets it read copies. */
export function useHistoryControls({ setEnabled, openPrivacySettings }: ClipboardHistoryState) {
  const turnOn = useCallback(() => void setEnabled(true), [setEnabled]);
  const turnOff = useCallback(() => void setEnabled(false), [setEnabled]);
  const openSettings = useCallback(() => void openPrivacySettings(), [openPrivacySettings]);
  return { turnOn, turnOff, openSettings };
}
