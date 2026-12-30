# ADR 0003: One live copy per note

**Status:** accepted. Steps 1 to 4 of the build order are done. The live copy is
`crates/live-note`, the open notes are `crates/open-notes`, and the app's side is
`src-tauri/src/live_notes`.

## The rule

Each open note has one live copy. Every window, pane and tab that shows the
note is a view of that copy. The file on disk is the saved form of it.

- While a note is open, the live copy is the truth.
- While a note is closed, the file is the truth.
- A view never saves. Only the live copy writes the file.

The live copy is in Compose's Rust process. All windows already share that
process, and it outlives any one window.

## What the writer sees

| Action | Result |
| --- | --- |
| Type in one window | The other windows show it at once |
| Type in two windows at once | Both edits stay |
| ⌘Z | Undoes what was typed in this window, not in another |
| Accept an assistant's change | ⌘Z in that window undoes it |
| Move the caret, scroll or fold | Only this view moves |
| Close one of two windows | The note stays open in the other |
| Edit in another app, a different part | Both edits stay, with no question |
| Edit in another app, the same lines | Compose asks which text to keep |
| Open a note through two workspaces | It is one note |

A workspace is a folder. The live copy belongs to the file, found by its real
path, so `PhD` and `PhD/Glasgow` give the same copy of a note that is in both.

## Today

Each window's page holds its own text (`fileContents` in the store) and saves
it. With one window that is one copy. With two it would be two.

Two faults come from that design:

1. **Another app's edit can be lost during a save.** `write_at` checks the
   file's time, then replaces the file. An edit between those two steps is
   replaced unseen.
2. **Comments do not follow the text.** The editor reports each change with an
   empty list of edits, so `applyDocumentChangesToComments` never runs. A
   comment keeps its old position when text is typed above it.

This design removes both. It also asks less often: today any change to a file
with unsaved typing asks which text to keep, whichever lines changed.

## How an edit travels

```
window A ──push(version, edits)──▶ live copy ──update(version, edits)──▶ A and B
                                      │
                                      └──save──▶ file ──watcher──▶ live copy
```

1. The live copy has a version, which goes up by one with each accepted edit.
2. A window shows typing at once, then pushes it with the version it was
   written against.
3. If that version is the newest, the live copy takes the edit and tells every
   window.
4. If not, the live copy refuses and sends the edits the window has not seen.
   The window moves its own edits over them and pushes again.
5. A window has one push on its way at a time. More typing waits for the next.
6. Every update carries its version. A window skips one it has, and asks again
   when there is a gap. Late or repeated messages do no harm.

Moving edits over other edits is done in the window by CodeMirror's own
`@codemirror/collab` (MIT, one dependency, which we already have). Rust never
has to do it. It only applies an edit written against the newest text.

## What the live copy holds

| Part | Why |
| --- | --- |
| Body text, in a rope | An edit costs the same anywhere in the note |
| Front matter, as its own part | The editor shows only the body. Properties edits the rest |
| Line endings | The editor counts every line break as one character |
| Version and recent edits | For windows that are behind |
| The text last read from or written to the file | To see what another app changed |
| The windows showing it | To tell them, and to know when to let go |

- **Front matter.** The live copy alone decides where the body starts, and
  windows show the body they are given. A window that decided for itself could
  put every edit in the wrong place. The place is found when the note opens and
  then kept, so blank lines or fields typed at the top of the body stay there.
  A new head reaches the windows as an update.
- **Positions.** CodeMirror counts UTF-16 units and Rust counts bytes. The rope
  converts between them. Tests use Yoruba tone marks and emoji.
- **Recent edits** are kept until every window has them, up to 8 MB. A window
  further behind gets the whole text again, and how many of its edits are in it, so
  it puts back only the others. It loses only its undo list for that note.
- **Letting go.** With no view left and nothing unsaved, the copy is dropped.
- **Locks.** One lock for each note. It is never held while reading or writing
  a file or telling a window.

## Saving

The live copy saves one second after the last edit, and at least every five
seconds while typing goes on. It also saves on ⌘S, before a note closes, and
before an assistant run starts. The `compose` command is a separate program, so
it reads the file. Quitting asks each window to push what it still holds, then
saves. That uses the wait `quit.rs` already has.

A save must not replace text it has not seen:

1. Write the new text beside the note.
2. Swap the two files in one step (`renamex_np` with `RENAME_SWAP`).
3. Look at the file that came out. If it is the one we knew, delete it.
4. If it is not, another app got there first. Put its text in version history,
   and treat it as an outside edit. When it changed the same lines as we did,
   the file keeps our text while Compose asks.

One save runs at a time, and a file read is not trusted if a save overlapped it.
The read may have the older text, which would look like another app undoing the
newer. `start_reading` before the read lets the live copy tell, and it answers
`ReadAgain`.

Some network drives cannot swap. There the save checks and then replaces, as
it does today. If Compose stops between steps 2 and 3, the old file is still
beside the note, and goes into version history at the next open.

## Edits from outside

Another app, an assistant or iCloud changes the file. The live copy compares
three texts: the one it last knew on disk, the new one on disk, and its own.

- **Different lines:** the outside change joins the live copy as an edit.
  Carets, scroll and undo survive, because the note is not replaced.
- **Next to each other:** changes to neighbouring lines both stay. A line put in
  right beside a changed line asks, because either could belong first.
- **Same lines:** saving stops and Compose asks: keep mine, or use the other.
  The text not chosen goes into version history first.
- **Changed again while Compose asks:** the new text takes the place of the one
  asked about. When a save had put our text in the file, a change to other lines
  of it is in either answer.
- **Deleted file:** autosave does not bring it back, as today. ⌘S does.
- **Renamed in Compose:** the live copy moves with the file.

## Things that use a note's text

| User | Change |
| --- | --- |
| Editor | Attaches to the live copy instead of taking `value` and `onChange` |
| Plain text files | The same, without Markdown |
| Properties | Sends a front matter edit. The last one wins |
| Comments | The live copy moves their positions with each edit |
| Chat, search, export, word count | Read the live copy |
| Version history | Recorded by the save, for each workspace that has the note |
| Large files (over 2 MB) | Already one shared copy in Rust. Must tell other windows to read again |
| Quick notes | Unchanged. A draft is not a file yet |

About 30 files in `src` read `fileContents`. The store keeps a read-only copy
for them, refreshed after a pause in typing, so most do not change. Only the
code that writes to it goes.

Comments belong to a workspace. A note in two workspaces keeps two lists, and
both follow the text.

## Checked with TLA+

[SharedNote.tla](0003-shared-note/SharedNote.tla) models the windows, the live
copy, the file and another app, with messages in any order.

| Run | States | Result |
| --- | --- | --- |
| Two windows, one edit each, one outside edit | 2,901,413 | Holds |
| One window, two edits, two outside edits | 490,039 | Holds |
| Same rules, but a read that a save overlapped is trusted | stopped at the fault | **A saved edit is undone** |
| Same rules, but the save replaces as it does today | stopped at the fault | **An outside edit is lost** |
| Live copy takes edits against an old version | stopped at the fault | **Fails**, as it should |

What holds: no typed edit is lost, no outside edit is lost, no edit is applied
twice, all windows have the same text in the same order, and once typing stops
the windows and the file agree.

The model does not cover:

- where text lands when two windows type in the same place
- edits to the same lines from outside, and the question Compose asks
- undo, line endings, front matter and comments
- a page that crashes, which can lose keys not yet pushed

The first is `@codemirror/collab`'s work, tested with random edits through the
real editor. The rest get ordinary tests, with a real WebKit window for undo.

## Limits

- An app that read the note before our save and writes after it puts its old
  text back. That looks the same as someone deleting our edit. Version history
  has the text.
- Two edits to different lines can both stay and still not make sense together.
- One Mac only. Two Macs on iCloud are still outside edits to each other.

## Risks to try first

1. **Tables.** A table cell is edited by the browser, not CodeMirror. An update
   from another window during that is the likeliest thing to break.
2. **Accents and input methods.** An update must not break off a letter that is
   half typed.
3. **Speed.** Typing now sends a message for each push. The typing benchmark
   must not get slower.

## Build order

1. The live copy in Rust, with random tests against a plain string.
2. live-markdown attaches to a shared text. Two editors in one page, in
   WebKit, with tables, accents and undo. The three risks are settled here.
3. Compose's one window moves to the live copy. Fixes the faults above.
   This can ship alone.
4. Several windows, each with its own tabs, sidebar and chat.
5. Split view.

New packages: `@codemirror/collab` for the editor, and for Rust a rope
(`ropey`) and a line comparison (`similar`).

## Not chosen

- **One window owns a note.** Simple, but the note cannot be open twice.
- **Windows send whole texts to each other.** The last text sent
  overwrites what the other window typed.
- **A CRDT (Yjs, Automerge).** Made for copies with no centre. We have one, and
  would keep a second form of every note.
- **Live copy in the main window's page.** It goes when that window closes.
