import { useLayoutEffect, useRef, type RefObject } from "react";

import { placeByLine, type LineOnScreen } from "./placeByLine";

/** Keeps a fixed box beside `line`, at each size the box or the window gets. */
export function usePlaceByLine<Box extends HTMLElement>(line: LineOnScreen): RefObject<Box> {
  const ref = useRef<Box>(null);
  const { left, top, bottom } = line;
  useLayoutEffect(() => {
    const box = ref.current;
    if (!box) return;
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
  }, [left, top, bottom]);
  return ref;
}
