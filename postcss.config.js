import autoprefixer from "autoprefixer";
import tailwindcss from "tailwindcss";

/**
 * Leaves out Carbon's fluid button sets, which Compose does not use. Their
 * `:has(:nth-child(2):last-child)` makes WebKit count the siblings of every
 * element added to the page, so a long line in the editor took time by the
 * square of its length.
 */
export const dropFluidButtonSets = {
  postcssPlugin: "compose-drop-fluid-button-sets",
  Rule(rule) {
    const kept = rule.selectors.filter((selector) => !selector.includes("--btn-set--fluid"));
    if (kept.length === 0) rule.remove();
    else if (kept.length < rule.selectors.length) rule.selectors = kept;
  },
};

export default { plugins: [tailwindcss, dropFluidButtonSets, autoprefixer] };
