//! `window.deckcraft`: the page command API (`craft::web_api`) over the
//! app's own control channel, the one the desktop control server drives (`docs/control-protocol.md`).
//!
//! The crate owns the JavaScript side (`request`, `execute`, `commands`, `docInspect`, `uiInspect`,
//! `screenshot`, as promises with a timeout). This module is DeckCraft's part: a page request that
//! queues a [`ControlRequest`](craft::automation::control::ControlRequest) for the app, which answers it on its next frame, and waits for the
//! reply. A call the page gave up on is released ([`Pending`]), so the app skips it if it has not started it, instead of
//! applying a command the page was told had failed.

use std::sync::mpsc::{Receiver, TryRecvError};

use craft::automation::control::Dispatch;
use serde_json::{Value, json};

/// How often a waiting call looks for the app's reply, in milliseconds (about a frame).
#[cfg(target_arch = "wasm32")]
const POLL_MS: i32 = 16;

/// A queued control request whose reply has not arrived. Dropping it before the reply (the page's
/// timeout fired, or the call was abandoned) releases the request: the app skips it if it has not started it (one it has taken still finishes).
struct Pending {
    reply: Receiver<Value>,
    dispatch: Dispatch,
    answered: bool,
}

impl Pending {
    /// `Some` once the app has answered or gone away; `None` while the request is still waiting.
    fn poll(&mut self) -> Option<Value> {
        match self.reply.try_recv() {
            Ok(reply) => {
                self.answered = true;
                Some(reply)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.answered = true;
                Some(json!({"ok": false, "error": "the app dropped the request"}))
            }
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if !self.answered {
            self.dispatch.give_up();
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::install;

#[cfg(target_arch = "wasm32")]
mod web {
    use std::rc::Rc;
    use std::sync::mpsc::{Receiver, channel};

    use craft::automation::control::ControlRequest;
    use craft::web_api::methods::Methods;
    use craft::web_api::page::{PageApi, Request};
    use serde_json::json;
    use wasm_bindgen_futures::JsFuture;

    use super::{POLL_MS, Pending};

    /// The app id in `window.<app>`.
    const APP: &str = "deckcraft";

    /// Return the app's control queue and put `window.deckcraft` on the page. An existing
    /// `window.deckcraft` keeps the functions it already has.
    pub fn install(ctx: egui::Context) -> (Receiver<ControlRequest>, super::WriterQueue) {
        let (writer, pending_writer) = channel::<ControlRequest>();
        let (queue, requests) = channel::<ControlRequest>();
        let request: Request = Rc::new(move |method, params| {
            let (control, reply) = ControlRequest::new(method, params);
            let mut pending = Pending { reply, dispatch: control.dispatch.clone(), answered: false };
            let sender = if control.method == "webos.deckcraft" { &writer } else { &queue };
            if sender.send(control).is_err() {
                pending.answered = true;
                return Box::pin(async { json!({"ok": false, "error": "the app is not running"}) });
            }
            ctx.request_repaint();
            Box::pin(async move {
                loop {
                    if let Some(reply) = pending.poll() {
                        return reply;
                    }
                    sleep(POLL_MS).await;
                }
            })
        });
        if let Err(e) = Rc::new(PageApi::new(APP, Methods::default(), request)).install() {
            log::warn!("couldn't install window.{APP}: {e:?}");
        }
        (requests, super::WriterQueue { requests: pending_writer, cursor: Default::default() })
    }

    async fn sleep(ms: i32) {
        let promise = js_sys::Promise::new(&mut |resolve, _| {
            if let Some(window) = web_sys::window() {
                let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
            }
        });
        let _ = JsFuture::from(promise).await;
    }
}

#[cfg(test)]
mod tests {
    use craft::automation::control::ControlRequest;

    use super::*;

    #[test]
    fn a_call_the_page_gave_up_on_is_released_so_the_app_skips_it() {
        let (control, reply) = ControlRequest::new("document.inspect", json!({}));
        let mut waiting = Pending { reply, dispatch: control.dispatch.clone(), answered: false };
        assert!(waiting.poll().is_none());
        drop(waiting);
        assert!(!control.dispatch.start(), "the app must not run a request the page was told had failed");
    }
}

#[cfg(target_arch = "wasm32")]
pub struct WriterQueue {
    requests: Receiver<craft::automation::control::ControlRequest>,
    cursor: deckcraft_mcp::webos::Writer,
}

#[cfg(target_arch = "wasm32")]
impl WriterQueue {
    pub fn poll(&mut self, app: &mut deckcraft_ui_egui::SlideApp, ctx: &egui::Context) {
        while let Ok(req) = self.requests.try_recv() {
            if !req.dispatch.start() {
                continue;
            }
            let answer = match self.apply(app, ctx, &req.params) {
                Ok(result) => json!({"ok":true,"result":result}),
                Err(error) => json!({"ok":false,"error":error}),
            };
            let _ = req.reply.send(answer);
            ctx.request_repaint();
        }
    }

    fn apply(&mut self, app: &mut deckcraft_ui_egui::SlideApp, ctx: &egui::Context, params: &Value) -> Result<Value, String> {
        use wasm_bindgen::{JsCast, JsValue};
        if let Some(owner) = params["release"].as_str() {
            self.cursor.release(owner);
            return Ok(Value::Null);
        }
        let encoded = params["instruction"].as_str().filter(|s| s.len() <= 32768).ok_or("Invalid instruction.")?;
        let packet: Value = serde_json::from_str(encoded).map_err(|_| "Invalid instruction.")?;
        let owner = packet["owner"].as_str().filter(|o| !o.is_empty()).ok_or("Missing writer.")?;
        let doc = app.session.active().ok_or("Presentation closed.")?;
        if !app.host_document_idle()
            || app.show.is_some()
            || packet["documentId"] != doc.uid.to_string()
            || packet["revision"] != doc.revision.to_string()
        {
            return Err("Presentation changed or busy.".into());
        }
        let win = web_sys::window().ok_or("Window closed.")?;
        let check = js_sys::Reflect::get(&win, &JsValue::from_str("__webosDeckGrant"))
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
            .ok_or("Writer disconnected.")?;
        if check.call1(&JsValue::UNDEFINED, &JsValue::from_str(encoded)).ok().and_then(|v| v.as_bool()) != Some(true) {
            return Err("Expired presentation request.".into());
        }
        let name = packet["name"].as_str().ok_or("Missing tool.")?;
        let args = &packet["arguments"];
        match name {
            "save_presentation" => app.run("host.prepareSave", args.clone()),
            "call_app" if args["method"] == "ui.inspect" => {
                let state = deckcraft_ui_egui::control::inspect(app, ctx);
                let visible = json!({"tool":state["tool"],"window":state["window"],"slideRect":state["slideRect"],"selection":doc.selection});
                Ok(deckcraft_mcp::ToolResult::json(&visible).to_value())
            }
            "pointer" | "select_tool" | "key" | "type_text" => {
                use craft::automation::control::{ControlRequest, Reply};
                let (method, p) = match name {
                    "pointer" => ("ui.pointer", args.clone()),
                    "select_tool" => ("ui.tool.select", args.clone()),
                    "key" => ("engine.key", json!({"key":args["key"]})),
                    _ => ("engine.text", args.clone()),
                };
                let (control, _) = ControlRequest::new(method, p);
                let Reply::Done(reply) = deckcraft_ui_egui::control::handle(app, ctx, &control) else {
                    return Err("Input did not complete.".into());
                };
                if reply["ok"] != true || reply["result"]["handled"] == false {
                    return Err("Select a suitable target in the visible slide.".into());
                }
                // Each shared gesture starts from idle. Close only the text edit it just opened.
                if app.session.active().is_some_and(|d| d.selection.text.is_some()) {
                    app.run("text.exit", json!({}))?;
                }
                let mut result = deckcraft_mcp::ToolResult::json(&reply["result"]).to_value();
                result["shared"] = json!(true);
                Ok(result)
            }
            "screenshot" | "render_slide" | "export" => Ok(json!({"capture":true})),
            _ => self.cursor.apply(&mut app.session, owner, name, args),
        }
    }
}
