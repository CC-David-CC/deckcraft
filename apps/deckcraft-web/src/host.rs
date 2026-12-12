//! The host bridge, for pages that embed DeckCraft and keep its files (a Nextcloud app, a personal
//! file server). The messages and the two transports are `craft-web-host`'s
//! (storytold/craft-libs), the same contract as the other Craft apps' bridges, with the
//! `deckcraft:` prefix. This module is DeckCraft's part of it.
//!
//! - `?host=parent` (an `<iframe>`) talks to the same-origin parent over `postMessage`;
//!   `data-host="page"` on the canvas (the page's own document, no iframe) uses DOM
//!   `CustomEvent`s on the canvas instead. `?host=parent` wins when both are present. With no
//!   parent, or a parent on another origin, there is no bridge: the normal app with downloads.
//! - `deckcraft:ready` (to the host): sent once the app is running and listening; send a file now. DeckCraft
//!   reads bytes, so it says `file: false` and a host sends `bytes`. `openResult: true` advertises correlated adoption results.
//! - `deckcraft:open` (from the host): `{ id?, name, bytes }`, bytes an `ArrayBuffer` or
//!   `Uint8Array`, name a bare file name. It opens like a file picked with File › Open on the
//!   desktop: a presentation sent with its name (.pptx, .potx, .ppsx, .deckcraft) has that name
//!   as its file, so Save goes back to it; an outline (.txt, .md, .rtf), a file without a name and
//!   a damaged file open untitled.
//! - `deckcraft:save` (to the host): `{ name, saveAs, bytes }` (with the bytes as a transferred `ArrayBuffer` over `postMessage`) for
//!   every file DeckCraft would otherwise download. Document saves carry `id`, `documentId`, editor `revision`, `operation` and `documentSave: true`; the host
//!   answers `deckcraft:saved { id }` only after durable storage. Until confirmation the
//!   captured document remains unsaved. `deckcraft:save-failed` carries an explicit failed/cancelled/conflict/unknown outcome; unknown retains the no-retry guard. Exports remain copies. `saveAs` says whether the file becomes the presentation's file:
//!   - Save: `false`. It writes the opened file under its own name and format (a .pptx stays a
//!     .pptx), as the desktop app does. A name the parent never sent (an untitled presentation, an
//!     outline, a file sent without a name, a repaired copy of a damaged file, a file the user
//!     picked or dropped) is a new file: `true`, as for Save As, named `<title>.deckcraft` as
//!     Save suggests on the desktop.
//!   - Save As (File › Save As as .pptx or .deckcraft, Ctrl+Shift+S): `true`. The presentation is
//!     now that file; the next Save sends its name with `false`.
//!   - Export (PDF, pictures, outline, GIF, handouts, a Save As type that isn't a presentation)
//!     and Print: `false`. They are copies; the presentation's file stays the same.
//! - `deckcraft:dirty` whenever unsaved changes appear or go away, `deckcraft:failed` when the
//!   app couldn't start or refused a file of 2 GiB or larger.
//!
//! In host mode the app starts with an empty presentation instead of the sample, which gives way to
//! the first file the host sends; the host guards leaving the page, and `?author=` names the user
//! for comments.

use std::cell::RefCell;
use std::rc::Rc;

use craft::web_host::{Mode, web::Host};
use deckcraft_ui_egui::{HostSaveContext, Inbox, InboxEvent, Services, SlideApp};
use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};

/// The app id in the host messages (`deckcraft:ready`).
const APP: &str = "deckcraft";

/// The name `craft-web-host` gives an open request that carries none (it cleans a host's name and
/// falls back to this): no name is no file, so the presentation opens untitled.
const NAMELESS: &str = "document";

/// The largest file a host may send. File › Open on the desktop refuses anything over 2 GiB.
/// On wasm32 a `Vec` cannot hold 2 GiB (`isize::MAX` is one byte less), so a file of exactly
/// 2 GiB is refused too, before its bytes are copied.
const MAX_OPEN_BYTES: f64 = 2_147_483_648.0;

/// The longest user name taken from `?author=` (the preferences' own limit).
const MAX_AUTHOR_CHARS: usize = 256;

struct PendingOpen {
    id: Option<String>,
    name: Option<String>,
    bytes: Vec<u8>,
}

#[derive(Clone)]
pub struct Bridge {
    host: Rc<Host>,
    canvas: web_sys::EventTarget,
    /// Files the host sent (the name, if it sent one), waiting for the next frame.
    opened: Rc<RefCell<Vec<PendingOpen>>>,
}

impl Bridge {
    /// The bridge for this page, or `None` when DeckCraft isn't hosted: no `?host=parent` and no
    /// `data-host="page"` on the canvas, an unframed `?host=parent` page (it stays the normal app
    /// with downloads), or a parent on another origin.
    pub fn detect(canvas: &web_sys::HtmlCanvasElement) -> Option<Self> {
        let host = Host::connect(APP, canvas)?;
        // An opaque origin (a file:// page in some browsers) can't be a postMessage target.
        if host.mode() == Mode::Parent && web_sys::window()?.location().origin().ok()? == "null" {
            return None;
        }
        Some(Self { host: Rc::new(host), canvas: canvas.clone().into(), opened: Rc::default() })
    }

    /// Hand saved and exported files to the host instead of downloading them, and hear the files
    /// it sends.
    pub fn connect(&self, services: &mut Services, ctx: egui::Context) {
        let inbox = services.inbox.clone().unwrap_or_default();
        services.inbox = Some(inbox.clone());
        self.listen(ctx, inbox);
        let bridge = self.clone();
        services.host_request = Some(Box::new(move |command, params, uid, revision| {
            let _ = bridge.post(
                "document-request",
                serde_json::json!({"command":command,"params":params,"documentId":uid.to_string(),"revision":revision.to_string()}),
            );
        }));
        let bridge = self.clone();
        services.host_save = Some(Box::new(move |name, bytes, save_as, context| {
            let base = std::path::Path::new(name).file_name().and_then(|p| p.to_str()).unwrap_or(name);
            bridge.post_identified_save(base, bytes, &context.id, save_as, context)
        }));
    }

    fn post(&self, kind: &str, data: serde_json::Value) -> Result<(), String> {
        let value = js_sys::JSON::parse(&data.to_string()).map_err(|_| "Could not encode host message")?;
        let event_type = format!("deckcraft:{kind}");
        if self.host.mode() == Mode::Parent {
            let window = web_sys::window().ok_or("Missing window")?;
            let parent = window.parent().ok().flatten().ok_or("Missing parent")?;
            let origin = window.location().origin().map_err(|_| "Missing origin")?;
            js_sys::Reflect::set(&value, &"type".into(), &event_type.into()).map_err(|_| "Invalid host message")?;
            parent.post_message(&value, &origin).map_err(|_| "Host message failed".to_string())
        } else {
            let init = web_sys::CustomEventInit::new();
            init.set_detail(&value);
            let event = web_sys::CustomEvent::new_with_event_init_dict(&event_type, &init).map_err(|_| "Invalid event")?;
            self.canvas.dispatch_event(&event).map(|_| ()).map_err(|_| "Host event failed".to_string())
        }
    }

    /// `?author=`: the host's name for the user signs new comments.
    pub fn set_author(app: &mut SlideApp, author: &str) {
        let author: String = author.trim().chars().take(MAX_AUTHOR_CHARS).collect();
        if !author.is_empty() {
            app.session.prefs.author = author;
        }
    }

    pub fn post_ready(&self) {
        let _ = self.post("ready", serde_json::json!({"version":"1","appVersion":env!("CARGO_PKG_VERSION"),"file":false,"openResult":true}));
    }

    /// The app couldn't start (no WebGPU or WebGL2, for example): let the host say so.
    pub fn post_failed(&self, error: &str) {
        let _ = self.host.post_failed(error, None);
    }

    /// Before each frame: open the files the host sent.
    pub fn open_files(&self, app: &mut SlideApp) {
        let opened = std::mem::take(&mut *self.opened.borrow_mut());
        for pending in opened {
            match app.open_from_host(pending.name.as_deref(), &pending.bytes) {
                Ok(outcome) => {
                    if let Some(id) = pending.id.as_deref() {
                        let document_id = outcome.document_id.to_string();
                        let revision = outcome.revision.to_string();
                        if let Err(error) = self.post(
                            "opened",
                            serde_json::json!({"id":id,"documentId":document_id,"revision":revision,"sourceRetained":outcome.source_path.is_some()}),
                        ) {
                            log::warn!("couldn't report opened document: {error}");
                        }
                    }
                }
                Err(error) => {
                    let _ = self.host.post_failed(&error, pending.id.as_deref());
                }
            }
        }
    }

    /// After each frame: tell the host when unsaved changes appear or go away (the crate does not
    /// repeat a state it already reported).
    pub fn report_dirty(&self, app: &SlideApp) {
        self.host.post_dirty(app.session.documents().iter().any(|d| d.is_dirty()));
    }

    fn post_identified_save(&self, name: &str, bytes: &[u8], id: &str, save_as: bool, context: &HostSaveContext) -> Result<(), String> {
        let value = js_sys::Object::new();
        let buffer = js_sys::Uint8Array::from(bytes).buffer();
        let set = |key: &str, field: JsValue| {
            js_sys::Reflect::set(&value, &JsValue::from_str(key), &field).map(|_| ()).map_err(|_| "Could not encode host save".to_string())
        };
        set("name", name.into())?;
        set("bytes", buffer.clone().into())?;
        set("id", id.into())?;
        set("saveAs", save_as.into())?;
        set("documentId", context.document.to_string().into())?;
        set("revision", context.revision.to_string().into())?;
        set("operation", (if save_as { "file.saveAs" } else { "file.save" }).into())?;
        set("documentSave", true.into())?;

        if self.host.mode() == Mode::Parent {
            set("type", "deckcraft:save".into())?;
            let window = web_sys::window().ok_or_else(|| "Host page unavailable".to_string())?;
            let parent = window.parent().map_err(|_| "Host page unavailable".to_string())?.ok_or_else(|| "Host page unavailable".to_string())?;
            let origin = window.location().origin().map_err(|_| "Host origin unavailable".to_string())?;
            parent.post_message_with_transfer(&value, &origin, &js_sys::Array::of1(&buffer)).map_err(|_| "Could not send host save".to_string())
        } else {
            let init = web_sys::CustomEventInit::new();
            init.set_detail(&value);
            let event =
                web_sys::CustomEvent::new_with_event_init_dict("deckcraft:save", &init).map_err(|_| "Could not send host save".to_string())?;
            self.canvas.dispatch_event(&event).map(|_| ()).map_err(|_| "Could not send host save".to_string())
        }
    }

    fn listen(&self, ctx: egui::Context, inbox: Inbox) {
        let opened = self.opened.clone();
        let host = self.host.clone();
        let deliver = Rc::new(move |kind: &str, data: JsValue| {
            let field = |k: &str| js_sys::Reflect::get(&data, &k.into()).unwrap_or(JsValue::UNDEFINED);
            let text = |k: &str| field(k).as_string();
            let id = text("id").filter(|s| !s.is_empty() && s.len() <= 4096);
            match kind {
                "deckcraft:open" => {
                    let bytes = field("bytes");
                    if !bytes.is_instance_of::<js_sys::ArrayBuffer>() || opened.borrow().len() >= 8 {
                        let _ = host.post_failed("Expected transferred bytes and an available file slot", id.as_deref());
                        return;
                    }
                    let array = js_sys::Uint8Array::new(&bytes);
                    if f64::from(array.length()) >= MAX_OPEN_BYTES {
                        let _ = host.post_failed("The presentation is too large", id.as_deref());
                        return;
                    }
                    let name = text("name").filter(|s| !s.is_empty() && s != NAMELESS);
                    opened.borrow_mut().push(PendingOpen { id, name, bytes: array.to_vec() });
                }
                "deckcraft:saved" | "deckcraft:save-failed" => {
                    let Some(id) = id else { return };
                    let event = if kind == "deckcraft:saved" {
                        InboxEvent::HostSaved { id }
                    } else {
                        InboxEvent::HostSaveFailed {
                            id,
                            error: text("error").unwrap_or_else(|| "Save failed".into()),
                            uncertain: text("outcome").as_deref() == Some("unknown"),
                        }
                    };
                    inbox.lock().unwrap_or_else(|p| p.into_inner()).push(event);
                }
                _ => return,
            }
            ctx.request_repaint();
        });
        if self.host.mode() == Mode::Parent {
            let Some(window) = web_sys::window() else { return };
            let Ok(Some(parent)) = window.parent() else { return };
            let Ok(origin) = window.location().origin() else { return };
            let listener = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |event: web_sys::MessageEvent| {
                if event.origin() != origin || !event.source().is_some_and(|source| js_sys::Object::is(source.as_ref(), parent.as_ref())) {
                    return;
                }
                let data = event.data();
                if let Some(kind) = js_sys::Reflect::get(&data, &"type".into()).ok().and_then(|s| s.as_string()) {
                    deliver(&kind, data);
                }
            });
            if window.add_event_listener_with_callback("message", listener.as_ref().unchecked_ref()).is_ok() {
                listener.forget();
            }
        } else {
            for kind in ["deckcraft:open", "deckcraft:saved", "deckcraft:save-failed"] {
                let deliver = deliver.clone();
                let listener = Closure::<dyn FnMut(web_sys::CustomEvent)>::new(move |event: web_sys::CustomEvent| deliver(kind, event.detail()));
                if self.canvas.add_event_listener_with_callback(kind, listener.as_ref().unchecked_ref()).is_ok() {
                    listener.forget();
                }
            }
        }
    }
}
