import { useLayoutEffect, useRef, type RefObject } from "react";

import { placeByLine, type LineOnScreen } from "./placeByLine";

const NO_LINE: LineOnScreen = { left: 0, top: 0, bottom: 0 };

/** Keeps a fixed box beside `line`, at each size the box or the window gets.
 *  With no line the box stands where its styles put it. */
export function usePlaceByLine<Box extends HTMLElement>(line: LineOnScreen | null): RefObject<Box> {
  const ref = useRef<Box>(null);
  const isPlaced = line !== null;
  const { left, top, bottom } = line ?? NO_LINE;
  useLayoutEffect(() => {
    const box = ref.current;
    if (!box || !isPlaced) return;
    const place = () => {
      const at = placeByLine({ left, top, bottom }, { width: box.offsetWidth, height: box.offsetHeight }, { width: window.innerWidth, height: window.innerHeight });
      box.style.left = `${at.left}px`;
      box.style.top = `${at.top}px`;
    };
    place();
    const resized = new ResizeObserver(place);
    resized.observe(box);
    window.addEventListener("resize", place);
    return () => {
      resized.disconnect();
      window.removeEventListener("resize", place);
    };
  }, [isPlaced, left, top, bottom]);
  return ref;
}
