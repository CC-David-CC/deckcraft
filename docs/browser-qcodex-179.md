# Edit speaker notes with DeckCraft and browser QCodex 0.179

## Signed browser check on 21 December 2026

[ksu.codes](https://ksu.codes/) · browser QCodex 0.179.0 · viewer `daa756588e8b`

Ask QCodex to change only the second slide’s speaker notes and save to the same file. Name the presentation in the first request and keep that presentation linked.

The signed test created a two-slide shipping update and changed the second note to “Three orders await pickup on Tuesday”. Both `mcp__deckcraft__save_presentation` calls returned `saved: true` with the expected path. QCodex reported the new note and the save confirmation. An exploratory batch and an overlapping inspection were refused. QCodex recovered with individual inspections. Of the 45 files inside the PPTX, only `ppt/notesSlides/notesSlide2.xml` changed. An independent download and a fresh browser confirmed the result. The menu included all 27 DeckCraft functions, 12 common app functions and 13 terminal functions.

The signed Qwen4 run used 23 requests including the title, took 621 seconds and settled at 20,778 CC. Reopening from Files in a fresh browser used no model requests. These are results from one test.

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

The native server listed **27 tools**. A visible Linux window saved and reopened both presentations and their speaker notes.
Install matching `deckcraft` and `deckcraft-cli` binaries and configure the `deckcraft` MCP
server in your QCodex profile. Use `deckcraft-cli mcp --when-closed launch` as the command
in a graphical session. Set `--automation-read-root` and `--automation-write-root` to a dedicated project directory.
See the [native MCP guide](mcp.md) for file access and connection options.

The check left the window idle for 34 seconds before continuing. The connection refresh happens before a command. An uncertain edit is never replayed automatically.
The controlled window skips the startup update prompt. Manual update checks remain available.
The desktop tests used the native QCodex app server with scripted calls. They do not establish
that a model will select every listed tool.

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
