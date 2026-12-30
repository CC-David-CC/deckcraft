# Edit speaker notes with DeckCraft and browser QCodex 0.179

## Confirming a save after AutoSave

On this branch a successful AutoSave records the file revision and the
editor state that produced it. If QCodex calls `save_presentation` afterward,
DeckCraft checks both before confirming the same save. It skips a duplicate
write. A replacement by another writer invalidates the receipt even if every
byte matches. For a connected presentation, use `inspect_slide` to
check the current slides and notes.

The browser tests delayed the request until AutoSave had finished. Two
explicit saves preserved the write count. A different writer's revision was
refused. Both PPTX files reopened with the expected notes. The mobile check
used touch emulation. Run `node --test webos/mcp.test.mjs` for the receipt
tests.

## Earlier browser checks

**21 December 2026 · Browser QCodex 0.179.0 · [ksu.codes](https://ksu.codes/)**

Viewer `44d8252d` offered 27 functions under `mcp__deckcraft`. The five-editor profile
offered 236 app functions across eight namespaces. Its terminal tools are counted separately.
The signed checks used Qwen4 on R730 and disposable files. Costs describe individual runs.

A signed chat created two slides with speaker notes, saved and reopened the deck, then
changed only the second note. An independent PPTX check and a fresh browser confirmed the
revised file. QCodex received an inconclusive result for the second save. Opening the same
file again while connected also failed. Inspect the file before trying another save.
These two turns used 22 requests including the title and settled at 26,670 CC.

## Linux desktop with QCodex

Use matching `deckcraft` and `deckcraft-cli` binaries in a graphical session with the suite’s
`AI-MCP` integration enabled. Register the CLI as the `deckcraft` MCP server in QCodex.
The tested arguments were `mcp --when-closed launch`. The server listed **27 tools**.

Check the agent folders in **Preferences → AI Integrations**. The default is
`Documents/ArtCraft/Agents/DeckCraft` under the user’s home directory. Ask QCodex to check
`mcp__deckcraft__agent_folders` before opening or saving a file. In this build, adding the CLI’s `--automation-read-root` and `--automation-write-root` flags
selects a headless session. Set the visible window’s agent folders in the app.
See the [native MCP guide](mcp.md).

Use a disposable copy of the example below. Start a fresh QCodex chat and try this request.

> Open Monday.pptx in DeckCraft. Change only the second slide’s speaker notes to
> “Three orders await pickup on Tuesday” without final punctuation. Save as Tuesday.pptx.
> Check the notes in both files and keep the original unchanged.

QCodex recovered from one invalid slide index. It used `mcp__deckcraft__run_command`
and `mcp__deckcraft__save_presentation`. Eleven calls completed. The original kept its
digest. Reopening both files confirmed the new note and unchanged first note. LibreOffice
and PDFium rendered the same two slide images. Fifteen XML parts had different
serialization and equivalent content.

On 21 December 2026 we tested native QCodex 0.179.0 with Qwen4 on R730 in an isolated
Linux profile. The model used only DeckCraft tools. The app window stayed open after the turn.
The window appeared after 103.85 seconds and the task took 342.87 seconds, including
generation and the final reply. These are measurements of one test. See the [tested source](https://github.com/CC-David-CC/deckcraft/tree/1d4c91d86ab860c71001a024dcfb61c1923bf0df)
and the [five-editor comparison](https://github.com/CC-David-CC/WebOS/blob/ea67331656c7a2cb06c04cb483dbb44394aac1d7/docs/QCODEX-EDITOR-RELEASES.md#linux-desktop-checks-with-qcodex).

A separate scripted test continued after 34 seconds idle. The connection refreshes before
a command. An uncertain edit is never replayed automatically. The controlled window
skips the startup update prompt. Manual checks remain available.

## Check the notes on two slides

1. Make a slide titled **Dispatch** with “12 orders shipped” and a second titled **Pickup** with “3
   orders remain”. Choose **Notes** and type a different note below each slide. Save as
   `Documents/Dispatch.pptx`.
2. Reopen it from **Files**. Use **Save As** to create `Documents/Pickup.pptx`. Check the new
   filename before editing. A new name ends the old editor link.
3. On slide two, type enough notes to reach a fifth line. Use **Ctrl+Home** and **Ctrl+End** to
   move through the note. Scroll back to read an earlier line. The view should stay there until you
   edit or move the caret.
4. Save and reopen both files. Compare slide order, visible text and the speaker note attached to
   each slide. The original should still have its first version of the second note.

In a signed-in session, open **Apps** in QCodex and select **Edit together** for the copy. Try
this while viewing the first slide.

> Append “Confirm pickup on Tuesday” to the speaker notes on slide two. Keep all slide text and the
> first note intact. Save this copy and verify the notes after reopening.

The agent can work on another slide without moving your caret. Check the status bar for its slide.
Open **Undo · Separate** (**Undo** in narrow windows) to see whose change is next. In **Separate**
mode, Ctrl+Z and Ctrl+Y step through your own edits. **Shared** follows the combined edit order. If
someone edits during a save, inspect the deck and Files before deciding whether to save again.

## Tool scope

The [browser adapter](../webos/mcp.mjs) registers 27 tools under
[`mcp__deckcraft`](https://github.com/CC-David-CC/webos-qcodex/blob/229c79c2a23d24ddfeeda231e3471c52837414f961e47b0ca9b9a1fe77fafc22/server/deckcraft_catalog.py).
Start with `new_presentation` or `open_presentation` for a PPTX under `/workspace/`. Use
`add_slide` and `set_text` for content. Use `inspect_document` and `inspect_slide` for the agent’s
view.

**Slide two has index `1`.** Read its slide ID and current notes, then pass that ID and the
complete revised text to `run_command` with `slide.notes`. Use `save_presentation` for the PPTX.
The full name is `mcp__deckcraft__save_presentation`. The separate `export` function writes one
PNG.

The browser limits `call_app` to `ui.inspect` for the visible editor. The
[native MCP server](mcp.md) can also run headless. Human input can invalidate an outstanding
selection. Inspect again before continuing. A targeted `undo_human_edit` requires an explicit
request and a fresh inspection of that change.

## Build and evidence

At
[DeckCraft `18383575`](https://github.com/CC-David-CC/deckcraft/tree/18383575364c66b197c524d1d3d98cf13eb9e618),
the [hosted build](../webos/INTEGRATION.md#portable-browser-build) uses pinned fonts, Rust,
wasm-bindgen 0.2.129 and locked dependencies. Prepare the reviewed craft-text overlay with
`webos/prepare_notes.py` and use a fresh target for `webos/build.py --profile release`. Verify
`tools.buildConfiguration.speakerNotes` in the receipt. Supply `--deckcraft-site` to the
[WebOS viewer](https://github.com/CC-David-CC/WebOS/blob/b74031b39bf432e9c6ded30bc087215662ca14e7/docs/browser-qcodex-179-review.md#deckcraft-presentation-review).
The ARM64 browser integration needs Desktop, Files, the shared account and editor bridges, the
generated `mcp-tools.json` and the matching signed catalog.

Scripted Chromium checks exercised all 27 functions on Intel UHD 620 hardware and SwiftShader
software at 1360 px and 390 px touch emulation. Notes, caret movement, focus, interrupted saves and
reopening passed with synthetic files. Independent PPTX inspection checked slide order, text and
speaker-note relationships. See the [adapter tests](../webos/mcp.test.mjs).

Physical phones and full presentation playback still need separate checks.
