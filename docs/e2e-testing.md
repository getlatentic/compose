# End-to-end tests

`pnpm test:e2e` drives the real front end in WebKit, over the real Rust
commands, the way a user does: it types, clicks, picks from menus, then asserts
what is on screen and what landed on disk. It is a separate tier from the unit
tests (vitest, jsdom), the cargo tests and the WebKit geometry suite
(`pnpm test:browser`).

```bash
pnpm build:e2e-bridge   # once, and after Rust changes: builds e2e-bridge and e2e-native
pnpm test:e2e           # all flows; pass a path fragment to run one: pnpm test:e2e file-tree
```

It needs macOS, a Playwright WebKit build in `~/Library/Caches/ms-playwright`
(the newest installed one is used; nothing is downloaded) and `pdftotext`.
Set `CARGO_TARGET_DIR` for both commands if the Rust build lives elsewhere.

## Why this driver

| Option | Verdict |
| --- | --- |
| `tauri-driver` / WebDriver | Not supported on macOS: WKWebView has no WebDriver server. |
| Playwright against the Vite dev server, unmodified | The browser build uses an in-memory virtual workspace, so the file, trash and history code under test is not the shipped code. |
| Computer-use on a built `.app` | Real, but slow, needs the screen, and cannot run while the machine is in use. Kept for what nothing else reaches (below). |
| **Playwright WebKit + the shipped Rust commands behind a stdio bridge** | WebKit is the engine Compose ships on; the commands are the ones the app calls; the disk is real. Chosen. |

## How it fits together

```
vitest ── Playwright WebKit ── page ── Tauri IPC shim ── window.__e2eInvoke ──┐
 (e2e/**)                       (Vite dev server,       (e2e/support/            │
                                 real front end)         tauriShim.ts)           ▼
                                                                    e2e/support/app.ts routes each call to:
   real Rust command  ◄── e2e-bridge (stdio, Tauri mock runtime)   files, workspaces, comments, history,
                          src-tauri/src/e2e_bridge.rs              review, search, quick notes, clipboard store
   windowless AppKit  ◄── e2e-native (real Wry app, no window)     document_export_pdf (WKWebView + NSPrintOperation)
   idle-Mac stub      ◄── e2e/support/nativeStubs.ts               login items, Spotlight, agents, updater, …
```

- **`e2e-bridge`** (cargo feature `e2e-bridge`, off in every shipped build)
  registers the real `#[tauri::command]` functions on Tauri's mock runtime and
  serves them as JSON lines on stdin/stdout. The dispatch table and the ACL
  allow-list come from one macro list, so they cannot disagree. A command not
  on the list fails with "Command … not found" and is recorded.
- **`e2e-native`** builds a real Wry app with its windows removed and the
  `Prohibited` activation policy (no window, no Dock icon, no keychain), and
  runs `document_export_pdf` in it.
- **The shim** implements what `@tauri-apps/api` finds on
  `window.__TAURI_INTERNALS__`: commands, events, and a model of native menus
  that records the items the app asks for so a test can choose one by label.
- Quick notes and the clipboard use the real store; only the pasteboard
  watcher and the panel window are replaced (`e2e_seed_clipboard`,
  `capture_close`). `capture_save` shares `capture::save_note` with the shipped
  command.

## Isolation

Each test gets a fresh temp directory holding a private profile (config, data,
trash, SQLite) and a private workspace folder, deleted afterwards. The bridge
takes the profile path as its only argument, so it never reads the real
`~/Library/Application Support/ai.latentic.compose`, the app-group inbox or the
keychain. Nothing opens `/Applications/Compose.app` or a window on the desktop.
Clipboard *copy* actions are not exercised: they would write the real
pasteboard.

A test fails if the app makes an IPC call that neither the bridge nor a stub
answers, or reports an error to its own log (`report_client_error`), so a new
native dependency cannot slip in unnoticed.

## What each layer can and cannot cover

Covered here: list keys and Tab, file-tree create/rename (including
case-only)/delete/folder delete, unsaved edits surviving delete, history
restore, comments panel, quick-note save, clipboard view, theme picker, PDF
export, cross-file link.

Not covered, and where it is checked instead:

- **File-watcher events** (a file changed outside the app). The bridge has no
  window to hand the watcher; Rust has `watcher_fs_tests`.
- **Agent runs and the review/apply gate.** They need an agent process. Drive
  these in a test copy of the packaged app (see `RELEASE.md` §7).
- **The real native menus, windows, global shortcuts, Spotlight, Services,
  Quick Look, Share extension, signing, updater.** Packaged-app checks only.
- **WebKit differences between the Playwright build and the system WKWebView.**
  Close, not identical.

## Writing a test

```ts
const launch = useCompose();            // e2e/support/session.ts
it("…", async () => {
  const app = await launch({ files: { "A.md": "# A\n" } });
  await app.page.waitForSelector(".cm-content");
  // act through the UI; assert on screen (app.page) and on disk (app.read, app.list, app.trashed)
});
```

Pair every negative claim with a positive arm on the same mechanism (a rename
refused *and* a rename that succeeds), assert disk through `app.read`/`app.list`
rather than the tree, and never send Escape (the Claude desktop app takes it).
A test that documents a bug fixed in a dependency that has not shipped yet uses
`it.fails` with the reason; the run flips to red when the fix arrives.
