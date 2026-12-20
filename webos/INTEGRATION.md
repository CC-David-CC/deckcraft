# DeckCraft document host

The current candidate adds independent editing to the 26-tool baseline
at `3c140234`. Both registries now include 27 tools. Desktop and Chromium
acceptance uses synthetic presentations. Live WebOS acceptance is pending.

## Working on one presentation

The human and the attached agent each have a selection, slide, tool, pointer
and text caret. An outline and a caret mark the agent on the canvas. The
status bar identifies the slide when the agent works elsewhere. The MCP
`inspect_document` selection belongs to the agent. Use `call_app` with
`ui.inspect` to check the visible editor. Select a range or place an insertion
point for typing in an occupied box. Use `set_text` for deliberate replacement.

Choose **Undo · Separate** in the status bar (**Undo** in narrow windows)
to open **Human and agent undo history**.
**Separate** is the default. Ctrl+Z and Ctrl+Y step through the human's changes.
The agent uses `run_command` with `edit.undo` or `edit.redo` on its own history.
**Shared** lets either participant take the next step in the combined history.
The menu identifies the author. Switching leaves the changes in place. In
Separate mode, redo follows the participant who performed the undo.

If the person asks the agent to undo a human change, inspect the document,
check `latestHumanEdit.label` and pass the current `latestHumanEdit.editId`
as `editId` to `mcp__deckcraft__undo_human_edit`. This one action leaves the
history setting alone and assigns redo to the human. A revision change,
a replay or an overlapping change can cause refusal. Read the result and
inspect again before deciding how to proceed. Never retry a write blindly.

One agent view is active per link. A gesture must finish in a single call.
The engine stages the operation, checks pending notes, selection and gestures,
and rebases cancellation state before publishing. Ambiguous changes fail
without discarding the history step. The menu setting, cursors and undo
records live in the session and stay out of PPTX files. The
[earlier study](CURSOR-STUDY.md) describes the previous shared cursor.

## QCodex integration

Use the native registry emitted by `webos/build.py` as `mcp-tools.json`.
Discovery follows the native names. Browser-specific descriptions and argument
restrictions remain in the catalog. Check dispatch support before using a new tool.
Register the exported `deckcraftServer` with the shared application broker.
Pass `registerChatEditor` and `manualInput` to the mount, and expose
`api.deckcraft(link, name, args, signal, request)` through the terminal writer
under `deckcraft-mcp`. Keep the broker's one-use operation linked to the
terminal and preserve its cancellation signal. The browser uses one linked
presentation. A new file or Save As requires a new resource link. Read the
presentation again after a human edit.

The browser constrains the native arguments to this host. The command tool
supports notes by slide ID and single-step history. Batch reads inspect slides.
The app method inspects the visible cursor. Picture insertion takes a small
inline PNG. Export writes one PNG to a new account path. Only the desktop
provider exposes arbitrary local app methods. Each tool's generated schema and
description are the discovery source.

## Earlier document-host baseline

The earlier focused fork was at
`45463e6ba33aea1cdd664a27c4afd017ba35275a`, retaining its five WebOS arcs. Its
recorded upstream `main` is `6c52db01727b4d3cfb2e122770ce76de6a6fa71e`;
47 upstream-only commits and five fork-only commits were inspected locally.
No broad upstream merge is part of this integration.

`@webos/deckcraft` exports synchronous `mount(host)`. The view returns `element`,
`ready`, `dispose`, `focus`, `inspect`, `execute`, `requestClose`, `lifecycle`,
`fileBinding`, `checkpoint`, and `retry`. Accounts supplies explicit instance,
session, principal authority and authorization; Storage supplies account file
reads/version/conditional writes. Desktop supplies `newDocument(params)`,
`openFile(file)`, `activateFile(file)`, `importDocument(input)` and `closeView()`.
Initial `template` is an optional native New params object (`theme`, `template`,
or `sample`); `imported` is `{name,data}` with bounded base64 presentation bytes.

The application owns Rust model commands, presentation codecs, notes drafts,
undo and exact native identities. Runtime owns journal mechanics through
`@webos/deckcraft/recovery`; parent composition supplies an issuer/account-scoped
journal, discovery/restoration and Desktop captions/layout. No JavaScript editable
presentation model or alternative account store is introduced.

Prepared saves capture a native Arc, revision and ticket. Durable confirmation
uses the private native `host.acknowledgeSave` operation with the canonical account
path. Ordinary generic `saved` delivery messages cannot finalize document-host
writes. Later edits and undo stay in the native session. Public commands require
exact instance/session/native document/account-resource targets and explicit
caller authority; private `host.*` operations are excluded. Delegated commands
remain unavailable rather than inheriting the retained human grant.

New/Open/Close requests retain the current editor and go to Desktop. Both Files
and native Open must activate an existing editor for the account resource. Save As
is conditional at the existing source and create-only elsewhere; copy exports
are create-only, preserve identity, and are never acknowledged as document saves.
Unknown outcomes retain the native pending guard. Print currently produces a PDF
copy; no graphical print-dialog qualification is claimed.

Native recovery version 1 stores a `.deckcraft` ZIP holding the presentation,
embedded media and chart parts. It carries unfinished speaker notes separately
as bounded formatted text for their original slide. Recovery reopens that slide
with the notes still pending. The recovered draft stays out of the slide model
until ordinary editing or manual Save commits it. Existing snapshots without
the separate draft can still reopen. Slide typing and supported IME preedit
already live in the native document. Recovery does not reconstruct undo, general
selection, dialog state or platform IME ownership. An unresolved
external media resource or unfinished native edit dialog refuses a new checkpoint;
the previous committed journal record remains. Changed/unverifiable saved bases
require Save As to a different resource. Quiet untouched blanks remain explicitly
saveable.

Browser preferences and recent paths are persisted only under the explicit
issuer/account profile namespace; there is no global fallback. Existing browser
font additions are session-only and confined to their native iframe, and are not
claimed as persistent uploaded-font management. Current bundled fonts remain an
explicit pinned public input.

Finalization uses native pause leases after close decisions, with revision and
pending-notes rechecks. The native UI/control commands and binary adoption reject
mutations while paused. Desktop owns the single hosted navigation warning.
Closing the view ends its own presentation/playback/presenter popup; no external
shared service or job is owned by this adapter.
During sign-out, Desktop acquires the lease before revoking the account session.
Only finalization of that same paused native frame can run after revocation.
Account commands still require the active session.

Restricted ArtCraft logo/mark files are removed under the fork terms. The generic
licensed DeckCraft app icon, About, community/source links and contributor/model
credits remain, as do plain-text upstream attribution and original mark terms.

## Portable browser build

### Speaker notes in the browser release

In the hosted build, typing in a long note and moving the caret with the
keyboard should bring the current line into view. Scrolling to an earlier
line should keep it in view until the next edit or keyboard move.

The shared editor comes from the locked craft-text source. Prepare one
reviewed file for the isolated release build. Use a new scratch directory
outside the checkout and Cargo home.

```sh
python3 -IB webos/prepare_notes.py --craft-libs-origin "$CRAFT_LIBS_ORIGIN" \
  --output "$SCRATCH/notes"
```

In the build container, mount `$SCRATCH/notes/notes.rs` read-only over
`$CARGO_HOME/git/checkouts/craft-libs-d830b991a08c6c3d/c7f3ca3/crates/text/src/ui/notes.rs`
after mounting the prepared Cargo home. Keep the original checkout intact.
The hosted build uses a pinned Linux toolchain and its checkout layout.
Start with an empty `$DECKCRAFT_TARGET/wasm32-unknown-unknown/release`
directory or a fresh target. This prevents reusing a compiled copy of
the original editor under the same dependency revision.

The driver checks the original blob, the [notes change](notes-caret.patch),
the mounted source and the compiler dependency record. See
`tools.buildConfiguration.speakerNotes` in the build receipt. For the
development baseline, omit the mount and the release flag.

For the native test, apply [the keyboard fixture](tests/notes-caret-ui.patch)
only in a disposable test checkout. Run the following command in the prepared
test environment with fresh build outputs for the original and patched editor.

```sh
cargo test --locked --offline -p deckcraft-ui-egui --lib hosted_notes_follow_keyboard_caret_and_allow_manual_scroll
```

### Build the presentation editor

Use a clean reviewed app checkout after its native gates. Supply the clean
font checkout pinned in `webos/craft-fonts.rev`, three self-contained bare Git
providers, a prepared offline Cargo home, a separate compiler target and a new
external artifact directory. Use absolute paths.

```sh
python3 -IB webos/build.py --profile release --output "$ARTIFACT" --target-dir "$DECKCRAFT_TARGET" \
  --fonts "$CRAFT_FONTS" --craft-libs-origin "$CRAFT_LIBS_ORIGIN" \
  --egui-origin "$EGUI_ORIGIN" --winit-origin "$WINIT_ORIGIN" --jobs 6
```

The builder uses `nightly-2026-11-16`, `wasm-bindgen 0.2.129` and the exact
revisions in `Cargo.lock`. Both builds run locked and offline. Omit `--profile`
or pass `--profile development` for the default browser build. It uses the
`wasm32-unknown-unknown/debug` output and keeps the WASM name section for
symbolic stack traces.

`--profile release` passes `--release` to the browser build and reads
`wasm32-unknown-unknown/release/deckcraft-web.wasm`. The browser renderer
uses Cargo opt-level `z`, fat link-time optimization, one codegen unit
and panic abort. The receipt lists the four settings under
`tools.buildConfiguration.wasmProfile`. Release disables incremental
compilation, drops inherited Cargo profile overrides and rejects Cargo
configuration with profile tables or includes. Only this profile passes
`--remove-name-section` to wasm-bindgen.
This reduces download size but may leave function indices in stack traces.
The native registry generator keeps its development profile in both cases.

Use stable mount paths when repeating a build. The browser and registry
builds remap local Rust source paths under `/webos`. The builder packages the
WASM, snippets, bootstrap, CSS and notices and preserves the exact registry
bytes. `component-build.json` records file hashes, source and packaging commits
and the selected profile. Its `tools.buildConfiguration` records path remapping,
the source Cargo configuration hash, profile overrides, `removeNameSection`
and the incremental setting (null when Cargo chooses). Release requires the
compiled and packaging commits to match. Keep compiler and test outputs outside
source and web roots.

Run `python3 -IB -m unittest discover -s webos/tests` with Cargo on `PATH`.
The checks use a tiny offline Cargo project and simulated browser compiler
outputs.

## Qualification gates

`cargo xtask ci` is required before commits. Focused native tests cover canonical
save/undo/later edits, explicit clean blank Save, generic-ack rejection, recovery
with notes/media, pause leases, document requests and native profiles. Run
the synthetic adapter tests with `node --test webos/*.test.mjs`. In an isolated
checkout without the workspace package link, set `WEBOS_RUNTIME_AUTOSAVE_MODULE`
to the absolute path of `platform/runtime/src/account-autosave.mjs` in the
selected WebOS source. Native fidelity needs separate verification.

Actual-browser acceptance must independently create two slides with theme,
title/body text, image and notes; Save/Save As/reopen/fresh-context retrieval;
Files and native Open activation; delayed/failed/conflicting/unknown writes;
refresh/minimized/orphan/account-switch recovery; close decisions and native
pause lease; then inspect actual rendered output and strict console/network
results. Presenter/fullscreen entry/exit is separate from authoring. No claim is
made about every media codec, transition, export format, or immersive mode.
