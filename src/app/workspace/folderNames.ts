/** What to call each of these folders: its name, after as many of the folders it
 *  is in as tell it from another of the same name. */
export function distinctNames(folders: readonly { readonly name: string; readonly path: string }[]): string[] {
  const around = folders.map(({ path }) => path.split("/").filter(Boolean).slice(0, -1));
  const named = (at: number, depth: number) => [...(depth > 0 ? around[at].slice(-depth) : []), folders[at].name].join("/");
  return folders.map((_, at) => {
    let depth = 0;
    const isShared = () => folders.some((_other, index) => index !== at && named(index, depth) === named(at, depth));
    while (depth < around[at].length && isShared()) depth += 1;
    return named(at, depth);
  });
}
