export interface FormulaSymbol {
  /** How the button is read out. */
  readonly name: string;
  /** What the button shows. */
  readonly shown: string;
  /** What it types: `|` is where the caret, or the text selected, goes. */
  readonly typed: string;
}

export interface SymbolGroup {
  readonly key: string;
  readonly label: string;
  readonly symbols: readonly FormulaSymbol[];
}

const sign = (name: string, tex: string): FormulaSymbol => ({ name, shown: tex, typed: `${tex} |` });
const shape = (name: string, shown: string, typed: string): FormulaSymbol => ({ name, shown, typed });
const greek = (names: string): FormulaSymbol[] => names.split(" ").map((name) => sign(name, `\\${name}`));
const matrix = (name: string, kind: string): FormulaSymbol =>
  shape(name, `\\begin{${kind}}a&b\\\\c&d\\end{${kind}}`, `\\begin{${kind}} | & b \\\\ c & d \\end{${kind}}`);

export const SYMBOL_GROUPS: readonly SymbolGroup[] = [
  {
    key: "common",
    label: "Common",
    symbols: [
      shape("Fraction", "\\frac{a}{b}", "\\frac{|}{}"),
      shape("Square root", "\\sqrt{x}", "\\sqrt{|}"),
      shape("Power", "x^2", "^{|}"),
      shape("Index", "x_i", "_{|}"),
      shape("Sum", "\\sum", "\\sum_{|}^{}"),
      shape("Integral", "\\int", "\\int_{|}^{}"),
      shape("Product", "\\prod", "\\prod_{|}^{}"),
      shape("Limit", "\\lim", "\\lim_{| \\to }"),
      shape("Bar", "\\bar{x}", "\\bar{|}"),
      shape("Hat", "\\hat{x}", "\\hat{|}"),
      sign("Plus or minus", "\\pm"),
      sign("Times", "\\times"),
      sign("Dot", "\\cdot"),
      sign("Divided by", "\\div"),
      sign("Less or equal", "\\le"),
      sign("Greater or equal", "\\ge"),
      sign("Not equal", "\\ne"),
      sign("About equal", "\\approx"),
      sign("Infinity", "\\infty"),
      sign("Partial derivative", "\\partial"),
    ],
  },
  {
    key: "greek",
    label: "Greek",
    symbols: greek("alpha beta gamma delta epsilon theta lambda mu pi rho sigma tau phi chi psi omega eta zeta kappa xi Gamma Delta Theta Lambda Pi Sigma Phi Psi Omega Xi"),
  },
  {
    key: "arrows",
    label: "Arrows",
    symbols: [
      sign("Right arrow", "\\to"),
      sign("Left arrow", "\\leftarrow"),
      sign("Both ways arrow", "\\leftrightarrow"),
      sign("Implies", "\\Rightarrow"),
      sign("Implied by", "\\Leftarrow"),
      sign("If and only if", "\\Leftrightarrow"),
      sign("Maps to", "\\mapsto"),
      sign("Up arrow", "\\uparrow"),
      sign("Down arrow", "\\downarrow"),
      shape("Vector", "\\vec{v}", "\\vec{|}"),
    ],
  },
  {
    key: "logic",
    label: "Sets and logic",
    symbols: [
      sign("In", "\\in"),
      sign("Not in", "\\notin"),
      sign("Subset", "\\subset"),
      sign("Subset or equal", "\\subseteq"),
      sign("Union", "\\cup"),
      sign("Intersection", "\\cap"),
      sign("Empty set", "\\emptyset"),
      sign("For all", "\\forall"),
      sign("There is", "\\exists"),
      sign("Not", "\\neg"),
      sign("And", "\\land"),
      sign("Or", "\\lor"),
      sign("Real numbers", "\\mathbb{R}"),
      sign("Whole numbers", "\\mathbb{Z}"),
      sign("Natural numbers", "\\mathbb{N}"),
    ],
  },
  {
    key: "matrices",
    label: "Matrices",
    symbols: [
      matrix("Matrix in square brackets", "bmatrix"),
      matrix("Matrix in round brackets", "pmatrix"),
      matrix("Determinant", "vmatrix"),
      shape("Cases", "\\begin{cases}a\\\\b\\end{cases}", "\\begin{cases} | & \\text{if } x \\\\ b & \\text{otherwise} \\end{cases}"),
    ],
  },
];

export interface TypedText {
  readonly text: string;
  readonly from: number;
  readonly to: number;
}

const COMMAND_END = /\\[a-z]+$/i;

/** `field` with `typed` in place of what is selected, which goes where the
 *  `|` is. The caret stands there, or behind text that was selected. */
export function withSymbol(field: TypedText, typed: string): TypedText {
  const [open, close] = typed.split("|");
  const before = field.text.slice(0, field.from);
  const selected = field.text.slice(field.from, field.to);
  // `\pi` and a letter behind it would be another command.
  const gap = COMMAND_END.test(before) && /^[a-z]/i.test(typed) ? " " : "";
  const caret = before.length + gap.length + open.length + selected.length;
  return { text: before + gap + open + selected + close + field.text.slice(field.to), from: caret, to: caret };
}
