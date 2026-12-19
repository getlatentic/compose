import { useCallback, useEffect, useRef, useState } from "react";

import { popoverPosition, type PopoverPosition } from "./pickerModel";

/** Where the list is open (null while closed), and a press outside it closing it. */
export function usePickerPopover() {
  const [position, setPosition] = useState<PopoverPosition | null>(null);
  const buttonRef = useRef<HTMLButtonElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const close = useCallback(() => {
    setPosition(null);
    buttonRef.current?.focus();
  }, []);
  const open = useCallback(() => {
    const rect = buttonRef.current?.getBoundingClientRect();
    if (rect) setPosition(popoverPosition(rect, window.innerHeight));
  }, []);
  useEffect(() => {
    if (!position) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!buttonRef.current?.contains(target) && !listRef.current?.contains(target)) close();
    };
    document.addEventListener("pointerdown", onPointerDown);
    return () => document.removeEventListener("pointerdown", onPointerDown);
  }, [position, close]);
  return { position, open, close, buttonRef, listRef };
}
