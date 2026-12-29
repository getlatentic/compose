/** What to call each of these folders: its name, after the folder it is in where
 *  another has the same name. */
export function distinctNames(folders: readonly { readonly name: string; readonly path: string }[]): string[] {
  return folders.map((folder) => {
    const isShared = folders.some((other) => other !== folder && other.name === folder.name);
    const around = folder.path.split("/").filter(Boolean).slice(-2, -1)[0];
    return isShared && around ? `${around}/${folder.name}` : folder.name;
  });
}
