import type { CSSProperties, ReactNode } from "react";

export interface PickerItem {
  readonly id: string;
  readonly label: string;
  /** Drawn before the label: a swatch, a sample. */
  readonly leading?: ReactNode;
  /** Style for the label, e.g. a font sample's family. */
  readonly labelStyle?: CSSProperties;
}

export interface PickerSection {
  readonly title?: string;
  readonly items: readonly PickerItem[];
}
