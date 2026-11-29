# DeckCraft document host

This integration starts at Storytold DeckCraft
`f67d07f132609482297a8272a8620e197262a51e` and carries forward the WebOS
behavior at `e8bb6a752664666f55ad40339a07588434255fcb`, the gitlink in
WebOS `e6339b63a013abd53f5e5a5fe81a5c0fef631dc7`. Their merge base is
`6ebac8b9b3ad474dbb31a872e79b1146c2cf2174` with 15 WebOS-only and
56 selected-upstream-only commits.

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

Use a clean reviewed app source checkout after its native gates. The recipe takes
explicit clean font input at `webos/craft-fonts.rev`, four self-contained bare Git
providers, a separate compiler target and a new external artifact directory:

```sh
python3 webos/build.py --output "$ARTIFACT" --target-dir "$DECKCRAFT_TARGET" \
  --fonts "$CRAFT_FONTS" --craft-libs-origin "$CRAFT_LIBS_ORIGIN" \
  --egui-origin "$EGUI_ORIGIN" --vectorcraft-origin "$VECTORCRAFT_ORIGIN" \
  --winit-origin "$WINIT_ORIGIN" --jobs 8
```

Rust is pinned to nightly-2026-11-16 and wasm-bindgen CLI to lockfile version 0.2.129.
The recipe uses direct Cargo and wasm-bindgen, requires offline dependencies, and
packages the actual WASM/snippets/bootstrap/CSS graph and notices without changing
CSP. It uses the selected upstream Cargo.lock, including the shared library pin
`8fa4db64a9bb943520259ea95331a303ba788f21`. The WebOS frame opts into correlated
document operations through `documentHost=1`. Generic parent and page hosts use
the shared library protocol.
A component build receipt hashes the complete graph. Compiler and test outputs
must remain outside source and web roots.

## Qualification gates

`cargo xtask ci` is required before commits. Focused native tests cover canonical
save/undo/later edits, explicit clean blank Save, generic-ack rejection, recovery
with notes/media, pause leases, document requests and native profiles. Adapter
regressions run with `node --test webos/*.test.mjs`; their synthetic endpoint is
not native fidelity evidence.

Actual-browser acceptance must independently create two slides with theme,
title/body text, image and notes; Save/Save As/reopen/fresh-context retrieval;
Files and native Open activation; delayed/failed/conflicting/unknown writes;
refresh/minimized/orphan/account-switch recovery; close decisions and native
pause lease; then inspect actual rendered output and strict console/network
results. Presenter/fullscreen entry/exit is separate from authoring. No claim is
made about every media codec, transition, export format, or immersive mode.
