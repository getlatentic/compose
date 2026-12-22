# compose

`compose` works on the Markdown notes in the user's Compose workspaces, with no
window. Look things up as you need them; don't print everything.

## Find what you need

    compose api list                 resources and their verbs
    compose api list note            one resource, a line per method
    compose api describe note.new    parameters (JSON Schema) and an example
    compose api call note.new '{"folder":"Notes","title":"Plan"}'

`api call` always prints JSON; `-` reads the parameters from standard input.
`compose help RESOURCE VERB` gives the same command in its shell form, and
`compose help paths|output|exit` covers the rest.

## Usual requests

| Request | Command |
| --- | --- |
| Which workspaces are there | `compose workspace ls --json` |
| List a folder's notes | `compose note ls FOLDER --json` |
| Read a note | `compose note read NOTE` |
| Search a workspace | `compose workspace search FOLDER QUERY --json` |
| Add a note | `compose note new FOLDER TITLE --text TEXT` |
| Replace a note's text | `compose note write NOTE --text TEXT` |
| Undo a change | `compose note versions NOTE`, then `compose note restore NOTE REVISION` |
| Comment on a passage | `compose comment add NOTE --text PASSAGE COMMENT` |
| Make a PDF | `compose note export FOLDER -o book.pdf` |

## Take care

- `write` replaces the whole note. Read it first, and prefer your own file tools
  for a small edit.
- Trash with `compose note trash`, never `rm`: it can be recovered.
- Methods that change things say `"changes_things": true` in `describe`.
- Exit 3 means the thing you named is not there: list it, don't guess.
