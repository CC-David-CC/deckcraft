# Hosted save confirmation in the WebOS fork

WebOS saves complete asynchronously. The callback sends an opaque request ID,
the captured native document and revision, the `file.save` or `file.saveAs`
operation, and `documentSave: true`. The account adapter calls the private
`host.acknowledgeSave` command with the confirmed path after Storage confirms
the write. An explicit failed, cancelled or conflicting write leaves edits in
place and releases the pending ticket. An unknown outcome leaves the ticket
pending so a retry cannot overwrite a potentially committed write.

The editor captures an immutable Arc snapshot at serialization. A matching reply
sets that originating document's saved snapshot, leaving later edits dirty and
preserving the active document. Missing, wrong, duplicate and closed-document
replies cannot mark another document saved. Save As changes identity only after
confirmation. Pending saves are bounded, and a document cannot repeat an
unresolved save. Timeout records an unknown outcome and keeps that guard until a
definitive result resolves it. Inspect ui.inspect.pendingSaves for the real id,
documentId, revision and pending/unknown state. Those are operation identities,
not authentication or authorization grants.

Save-and-close intent targets the original document and closes it only when the
acknowledged snapshot remains current. A File view's return-to-editor intent is
bound to the precise view lifetime; closing and reopening Save As cannot let an
old completion close the new view. Native and browser commands use the same
save implementation. Direct native filesystem saves retain their synchronous
writer path.

## Shared browser hosts

The web shell uses the locked upstream `craft-web-host` for ordinary parent and
page embeds. Those hosts complete Save on successful delivery, matching DeckCraft's
shared browser protocol. The WebOS adapter requests `documentHost=1` from a
same-origin parent frame to enable correlated adoption and account receipts.
The browser validates the parent origin and source window on incoming messages.

## Captured command targets

Use `request(method, {documentId, ...params})` with the captured active document UID.
The native control owner validates it at dispatch, after any host authorization
wait. Stale or conflicting targets fail before commands or host save callbacks
run. `ui.inspect.documentTargeting` advertises `active-precondition-v1`; its
active and per-document identity/revision fields are authoritative editor state.
Account authorization and focus routing remain the responsibility of Desktop.

Revision: WEBOS-72 — native queued-command target validation.

## Correlated binary adoption

`ready.openResult: true` advertises native adoption results. Send a bounded `id`
with binary `deckcraft:open`; only after actual adoption the bridge replies
`deckcraft:opened {id,documentId,revision,sourceRetained}`. Failures use the same
request ID in `deckcraft:failed`. Do not bind by a later active-document query or
list index. The result belongs to the document created by that operation.

The same native adoption path keeps the source of valid named presentations,
leaves repaired/converted/unnamed input source-less, and replaces only the
untouched original host blank. Changed blanks and later documents remain.
The queue holds at most eight pending byte copies; this bounds transient work.
Native creation/open/adoption command responses also return documentId,
revision and path alongside their existing fields.

The host maps the request to its captured instance/session/account resource and
server SHA. Account access still requires the current authorized session.

Revision: WEBOS-74 — correlated binary adoption and stable operation outcomes.

## Account view qualification

The independent WebOS view now uses this protocol with Storage-owned account files.
See [account file bindings](ACCOUNT-FILES.md) for the historical account integration
and startup-save admission. Qualify the rebuilt app against current Desktop and
Storage, including a fresh reopen of the saved account bytes.

Revision: WEBOS-77 — explicit human account-view adapter.
