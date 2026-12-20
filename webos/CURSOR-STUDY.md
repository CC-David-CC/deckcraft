# Historical study of the shared DeckCraft cursor

This report describes the 26-tool baseline at `3c140234`. For the implemented independent cursors and participant history, see [the current integration guide](INTEGRATION.md).

## What the editor does today

WebOS generates the 26 names in `mcp-tools.json` from the Rust MCP registry. The assembly registers `deckcraftServer(appServer, tools, api)` with the shared broker under `deckcraft`. QCodex uses `mcp__deckcraft` and a local name such as `inspect_slide`. A transport with a flat name uses `mcp__deckcraft__inspect_slide`. Changes to the native catalog require a browser behavior review and a regenerated catalog. The Desktop and terminal do not keep independent lists of actions.

| Action | Browser ownership | Current behavior |
| --- | --- | --- |
| Inspect, select, go to slide, create shapes and edit text by ID | Agent | The agent selection is installed only for the duration of the command. An accessible status line reports its slide and shape IDs. |
| Speaker notes | Shared content | `run_command` with `slide.notes` targets an explicit slide ID and text. No keyboard focus is required. |
| Undo and redo | Shared history | `run_command` with `edit.undo` or `edit.redo` moves one step, including human edits. |
| Pointer, select tool, navigation keys and typing | Shared visible cursor | `pointer`, `select_tool`, `key` and `type_text` use the visible presentation selection. These operations may change the user's selected shape or drawing tool. Typing on a single selected shape replaces its text. |
| Render and screenshot | Read only | Render one explicit slide, or capture the active linked presentation view. |
| Files | Account | Open an exact workspace PPTX, conditionally save it, create a new PPTX copy, or export one slide to a fresh PNG. |

The shared cursor is an approved interim behavior. Check `call_app` with `ui.inspect` before shared input. Prefer `set_text` with an explicit shape ID for editing in the background. A human edit requires a new read. A keyboard or pointer event invalidates pending input. An incomplete pointer gesture is refused. An edit already executing on a native frame can finish. Verify its result before deciding whether another edit is needed.

The desktop MCP server controls its attached app window. Its regular selection and tool belong to that window. The browser selection swap only covers the explicitly linked Rust writer. A second visual caret for simultaneous text editing is still future work.

## Why full separation needs engine work

* `crates/engine/src/lib.rs` keeps the active slide, selected shapes, text selection and table cells in `Selection`. Each `DocState` also has one gesture and one input composition. The active drawing tool belongs to the whole `Session`.
* `crates/engine/src/keys.rs` starts text editing from the selected shape. The UI has a single keyboard focus and a separate pending notes buffer. Moving the OS pointer or feeding keystrokes cannot give an agent a different text composition.
* `crates/mcp/src/webos.rs` swaps only the selection during synchronous operations. It restores the human slide by stable ID and drops invalid shape references after history changes. The writer cannot safely swap a half-complete drag, text composition or IME draft across frames.
* `apps/deckcraft-web/src/api.rs` rechecks the document, revision and one-use grant on the real native frame. The idle check in `crates/ui-egui/src/document_host.rs` excludes unsettled edits, dialogs, saves and pause leases. Shared input uses the existing control handler. The browser adapter checks generation, binding and session again around asynchronous saves and captures.

## Proposed dual-cursor implementation

1. Give each editing participant a session-local selection, drawing tool, gesture, composition and typing history group. Key cursors by document and participant lifetime, with stable slide and shape IDs. Keep one presentation and one shared undo history.
2. Send pointer coordinates in slide points to the engine along with the participant identity. Keep OS focus, IME and clipboard on the human path. End a gesture on disconnect and discard its uncommitted preview. Reject or rebase stale targets by identity before applying a change.
3. Resolve insertion, deletion and slide reordering against both selections. Undo should restore document content while repairing each surviving cursor independently. If a shape disappears, clear its caret and cancel its draft. Editing the same text concurrently requires explicit conflict handling.
4. Draw an agent outline and labeled caret on the native canvas and in the browser. When the agent edits another slide, mark its thumbnail and announce the location without switching the person's slide. Remove only that agent's markers when its session ends.
5. Run the same tests with two simultaneous participants on desktop and WebAssembly. Cover disjoint edits, the same shape, a keyboard IME composition, a drag interrupted by a human edit, undo during a drag, a deleted slide, Save As, session loss and two writers. Require stable keyboard focus, matching PPTX relationships and no stale mutation after cancellation.

## Isolated evidence

The test used the ordinary DeckCraft launcher profile in a disposable Linux display, and a real Chromium WebAssembly editor with a synthetic Files store and private QCodex transport. The desktop and browser each exercised all 26 registered names. A human typed on the first slide while the agent edited notes on the second. Undo and redo preserved the first selection. Independent ZIP and XML reads checked slide order, both notes and their relationships, a saved copy and the original bytes. The browser also rejected a stale action, cancelled an in-flight gesture before dispatch, refused a collision and a changed file identity, and retained one write after an acknowledgment was lost. These are interleaved edits. The tests do not establish simultaneous independent drags or text composition.
