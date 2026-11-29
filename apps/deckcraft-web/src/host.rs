//! DeckCraft's shared browser host bridge and WebOS document messages.
//!
//! Ordinary hosts use craft-web-host's parent or canvas protocol. The trusted
//! WebOS frame opts into correlated adoption and durable account-save receipts.

use std::cell::RefCell;
use std::rc::Rc;

use craft_web_host::web::{FileData, Host, Message};
use deckcraft_ui_egui::{HostSaveContext, Inbox, InboxEvent, Services, SlideApp};
use js_sys::{Array, ArrayBuffer, Object, Reflect, Uint8Array};
use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
use web_sys::{HtmlCanvasElement, MessageEvent, UrlSearchParams, Window};

const APP: &str = "deckcraft";
const NAMELESS: &str = "document";
const MAX_OPEN_BYTES: f64 = 2_147_483_648.0;
const MAX_PENDING_OPENS: usize = 8;
const MAX_AUTHOR_CHARS: usize = 256;

struct PendingOpen {
    id: Option<String>,
    name: Option<String>,
    bytes: Vec<u8>,
}

#[derive(Clone)]
struct DocumentHost {
    parent: Window,
    origin: String,
}

impl DocumentHost {
    fn post(&self, kind: &str, fields: &[(&str, JsValue)], bytes: Option<&[u8]>) -> Result<(), String> {
        let message = Object::new();
        let set = |key: &str, value: &JsValue| Reflect::set(&message, &key.into(), value).map_err(js_error);
        set("type", &format!("{APP}:{kind}").into())?;
        for (key, value) in fields {
            set(key, value)?;
        }
        if let Some(bytes) = bytes {
            let buffer = Uint8Array::from(bytes).buffer();
            set("bytes", buffer.as_ref())?;
            self.parent.post_message_with_transfer(&message, &self.origin, &Array::of1(&buffer)).map_err(js_error)
        } else {
            self.parent.post_message(&message, &self.origin).map_err(js_error)
        }
    }

    fn listen(&self, bridge: Bridge, ctx: egui::Context, inbox: Inbox) -> Result<(), String> {
        let parent = self.parent.clone();
        let origin = self.origin.clone();
        let on_message = Closure::<dyn Fn(MessageEvent)>::new(move |event: MessageEvent| {
            if event.origin() != origin || !event.source().is_some_and(|source| Object::is(&source, &parent)) {
                return;
            }
            let data = event.data();
            let field = |key: &str| Reflect::get(&data, &key.into()).unwrap_or(JsValue::UNDEFINED);
            let Some(id) = field("id").as_string().filter(|id| !id.is_empty() && id.len() <= 128) else { return };
            match field("type").as_string().as_deref() {
                Some("deckcraft:open") => {
                    let name = craft_web_host::file_name(field("name").as_string().as_deref(), NAMELESS);
                    let bytes = field("bytes");
                    if let Some(array) = bytes.dyn_ref::<Uint8Array>() {
                        bridge.queue_open(Some(id), name, FileData::Bytes(array.clone()), &ctx);
                    } else if bytes.is_instance_of::<ArrayBuffer>() {
                        bridge.queue_open(Some(id), name, FileData::Bytes(Uint8Array::new(&bytes)), &ctx);
                    } else {
                        let _ = bridge.host.post_failed("DeckCraft requires transferred bytes for this open", Some(&id));
                    }
                }
                Some("deckcraft:save-failed") => {
                    let uncertain = match field("outcome").as_string().as_deref() {
                        Some("unknown") => true,
                        Some("failed" | "cancelled" | "conflict") => false,
                        _ => return,
                    };
                    let Some(error) = field("error").as_string() else { return };
                    inbox.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(InboxEvent::HostSaveFailed {
                        id,
                        error: error.chars().take(1024).collect(),
                        uncertain,
                    });
                    ctx.request_repaint();
                }
                // Successful account receipts arrive through private host.acknowledgeSave.
                _ => {}
            }
        });
        web_sys::window()
            .ok_or_else(|| "WebOS document window is unavailable".to_string())?
            .add_event_listener_with_callback("message", on_message.as_ref().unchecked_ref())
            .map_err(js_error)?;
        on_message.forget();
        Ok(())
    }
}

fn js_error(value: JsValue) -> String {
    value.as_string().unwrap_or_else(|| format!("{value:?}"))
}

#[derive(Clone)]
pub struct Bridge {
    host: Host,
    document_host: Option<DocumentHost>,
    opened: Rc<RefCell<Vec<PendingOpen>>>,
}

impl Bridge {
    pub fn detect(canvas: &HtmlCanvasElement) -> Option<Self> {
        let host = Host::connect(APP, canvas)?;
        let mut document_host = None;
        if host.mode() == craft_web_host::Mode::Parent {
            let window = web_sys::window()?;
            let location = window.location();
            let origin = location.origin().ok()?;
            if origin == "null" {
                return None;
            }
            let query = UrlSearchParams::new_with_str(&location.search().ok()?).ok()?;
            if query.get("documentHost").as_deref() == Some("1") {
                document_host = Some(DocumentHost { parent: window.parent().ok().flatten()?, origin });
            }
        }
        Some(Self { host, document_host, opened: Rc::default() })
    }

    pub fn is_document_host(&self) -> bool {
        self.document_host.is_some()
    }

    pub fn connect(&self, services: &mut Services, ctx: egui::Context) -> Result<(), String> {
        if let Some(document_host) = &self.document_host {
            let inbox = services.inbox.get_or_insert_with(Inbox::default).clone();
            document_host.listen(self.clone(), ctx, inbox)?;
            let document_host = document_host.clone();
            services.host_request = Some(Box::new(move |command, params, uid, revision| {
                let result = js_sys::JSON::parse(&params.to_string()).map_err(js_error).and_then(|params| {
                    document_host.post(
                        "document-request",
                        &[
                            ("command", command.into()),
                            ("params", params),
                            ("documentId", uid.to_string().into()),
                            ("revision", revision.to_string().into()),
                        ],
                        None,
                    )
                });
                if let Err(error) = result {
                    log::warn!("couldn't request a WebOS document: {error}");
                }
            }));
        } else {
            let bridge = self.clone();
            self.host.listen(move |message| {
                if let Message::Open { name, data } = message {
                    bridge.queue_open(None, name, data, &ctx);
                }
            });
        }
        services.host_save_on_delivery = !self.is_document_host();
        let bridge = self.clone();
        services.host_save = Some(Box::new(move |path, bytes, save_as, context: &HostSaveContext| {
            let name = craft_web_host::file_name(Some(path), NAMELESS);
            if let Some(document_host) = &bridge.document_host {
                document_host.post(
                    "save",
                    &[
                        ("id", context.id.as_str().into()),
                        ("documentId", context.document.to_string().into()),
                        ("revision", context.revision.to_string().into()),
                        ("operation", if save_as { "file.saveAs" } else { "file.save" }.into()),
                        ("documentSave", true.into()),
                        ("name", name.into()),
                        ("saveAs", save_as.into()),
                    ],
                    Some(bytes),
                )
            } else {
                bridge.host.post_save(&name, bytes, None, save_as)
            }
        }));
        let host = self.host.clone();
        services.download = Some(Box::new(move |path, bytes| {
            if let Err(error) = host.post_save(path, bytes, None, false) {
                log::error!("couldn't hand {path} to the page: {error}");
            }
        }));
        Ok(())
    }

    /// The host's name for the user signs new comments.
    pub fn set_author(app: &mut SlideApp, author: &str) {
        let author: String = author.trim().chars().take(MAX_AUTHOR_CHARS).collect();
        if !author.is_empty() {
            app.session.prefs.author = author;
        }
    }

    pub fn post_ready(&self) {
        let version = env!("CARGO_PKG_VERSION");
        let result = if let Some(document_host) = &self.document_host {
            document_host.post(
                "ready",
                &[("version", craft_web_host::VERSION.into()), ("appVersion", version.into()), ("file", false.into()), ("openResult", true.into())],
                None,
            )
        } else {
            self.host.post_ready(version, false)
        };
        if let Err(error) = result {
            log::warn!("couldn't report host readiness: {error}");
        }
    }

    pub fn post_failed(&self, error: &str) {
        let _ = self.host.post_failed(error, None);
    }

    pub fn open_files(&self, app: &mut SlideApp) {
        let opened = std::mem::take(&mut *self.opened.borrow_mut());
        for pending in opened {
            match app.open_from_host(pending.name.as_deref(), &pending.bytes) {
                Ok(outcome) => {
                    if let (Some(id), Some(document_host)) = (pending.id.as_deref(), &self.document_host)
                        && let Err(error) = document_host.post(
                            "opened",
                            &[
                                ("id", id.into()),
                                ("documentId", outcome.document_id.to_string().into()),
                                ("revision", outcome.revision.to_string().into()),
                                ("sourceRetained", outcome.source_path.is_some().into()),
                            ],
                            None,
                        )
                    {
                        log::warn!("couldn't report opened document: {error}");
                    }
                }
                Err(error) => {
                    let _ = self.host.post_failed(&error, pending.id.as_deref());
                }
            }
        }
    }

    pub fn report_dirty(&self, app: &SlideApp) {
        self.host.post_dirty(app.session.documents().iter().any(|d| d.is_dirty()));
    }

    fn queue_open(&self, id: Option<String>, name: String, data: FileData, ctx: &egui::Context) {
        if data.size() >= MAX_OPEN_BYTES {
            let _ = self.host.post_failed(&format!("{name} is 2 GiB or larger, which DeckCraft's web build cannot open"), id.as_deref());
            return;
        }
        let FileData::Bytes(array) = data else {
            let _ = self.host.post_failed("DeckCraft requires transferred bytes for this open", id.as_deref());
            return;
        };
        if self.opened.borrow().len() >= MAX_PENDING_OPENS {
            let _ = self.host.post_failed("Too many host opens are pending", id.as_deref());
            return;
        }
        let name = (name != NAMELESS).then_some(name);
        self.opened.borrow_mut().push(PendingOpen { id, name, bytes: array.to_vec() });
        ctx.request_repaint();
    }
}
