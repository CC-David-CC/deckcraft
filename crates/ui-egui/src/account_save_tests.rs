//! The web build framed by a page that keeps the files (`?host=parent`): what Save, Save As,
//! the exports and Print hand that page, under which name, and whether it is a new file.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::json;

use super::{Services, SlideApp};
use crate::Session;

fn edit(app: &mut SlideApp) {
    app.session.execute("slide.new", &json!({})).unwrap();
    assert!(app.session.active().unwrap().is_dirty());
}

fn path(app: &SlideApp) -> Option<String> {
    app.session.active().and_then(|d| d.path.clone())
}
/// A dispatcher that accepts bytes but waits for an explicit result from the test host.
type SaveContexts = Rc<RefCell<Vec<crate::HostSaveContext>>>;
fn pending_host() -> (SlideApp, crate::Inbox, SaveContexts) {
    let inbox: crate::Inbox = Default::default();
    let contexts: SaveContexts = Default::default();
    let sent = contexts.clone();
    let services = Services {
        inbox: Some(inbox.clone()),
        host_save: Some(Box::new(move |_: &str, _: &[u8], _: bool, context: &crate::HostSaveContext| {
            sent.borrow_mut().push(context.clone());
            Ok(())
        })),
        ..Default::default()
    };
    (crate::test_harness::account_app(Session::with_new(), services), inbox, contexts)
}

fn acknowledge(app: &mut SlideApp, inbox: &crate::Inbox, id: &str) {
    inbox.lock().unwrap().push(crate::InboxEvent::HostSaved { id: id.into() });
    app.drain_inbox();
}

#[test]
fn pending_host_save_needs_the_matching_acknowledgement() {
    let (mut app, inbox, sent) = pending_host();
    edit(&mut app);
    let result = app.run("file.save", json!({})).unwrap();
    let id = sent.borrow()[0].id.clone();
    assert_eq!(result["pending"], "save");
    assert_eq!(result["id"], id);
    assert!(app.session.doc().unwrap().is_dirty());
    assert_eq!(path(&app), None, "Save As cannot change identity before confirmation");
    assert!(app.run("file.save", json!({})).is_err());
    assert_eq!(sent.borrow().len(), 1, "a pending mutation is not blindly repeated");
    acknowledge(&mut app, &inbox, "not-the-request");
    assert!(app.session.doc().unwrap().is_dirty());
    acknowledge(&mut app, &inbox, &id);
    assert!(!app.session.doc().unwrap().is_dirty());
    assert!(path(&app).is_some());
    edit(&mut app);
    acknowledge(&mut app, &inbox, &id);
    assert!(app.session.doc().unwrap().is_dirty(), "duplicate acknowledgement cannot save a later edit");
}

#[test]
fn pending_host_acknowledgement_preserves_later_edits_and_the_active_document() {
    let (mut app, inbox, sent) = pending_host();
    edit(&mut app);
    app.save();
    let id = sent.borrow()[0].id.clone();
    let first = app.session.doc().unwrap().uid;
    let saved_slides = app.session.doc().unwrap().doc.slides.len();
    edit(&mut app);
    app.run("file.new", json!({})).unwrap();
    let active = app.session.doc().unwrap().uid;
    acknowledge(&mut app, &inbox, &id);
    assert_eq!(app.session.doc().unwrap().uid, active);
    assert_eq!(path(&app), None);
    let first = app.session.documents().iter().find(|doc| doc.uid == first).unwrap();
    assert!(first.is_dirty());
    assert_eq!(first.saved_doc.slides.len(), saved_slides);
    assert_eq!(first.doc.slides.len(), saved_slides + 1);
}

#[test]
fn closed_host_save_target_is_not_replaced_by_the_next_document() {
    let (mut app, inbox, sent) = pending_host();
    edit(&mut app);
    app.save();
    let id = sent.borrow()[0].id.clone();
    app.session.close_document(0);
    app.run("file.new", json!({})).unwrap();
    let active = app.session.doc().unwrap().uid;
    acknowledge(&mut app, &inbox, &id);
    assert_eq!(app.session.doc().unwrap().uid, active);
    assert_eq!(path(&app), None);
    assert!(app.pending_host_saves.is_empty());
}

#[test]
fn host_save_uncertainty_is_not_permission_to_repeat_the_mutation() {
    let (mut app, inbox, sent) = pending_host();
    edit(&mut app);
    app.save();
    let id = sent.borrow()[0].id.clone();
    app.pending_host_saves.get_mut(&id).unwrap().started = web_time::Instant::now() - std::time::Duration::from_secs(121);
    app.expire_host_saves();
    assert!(app.pending_host_saves[&id].uncertain);
    assert!(app.session.doc().unwrap().is_dirty());
    assert!(app.run("file.save", json!({})).is_err());
    assert_eq!(sent.borrow().len(), 1);
    acknowledge(&mut app, &inbox, &id);
    assert!(!app.session.doc().unwrap().is_dirty(), "a later definitive result can resolve uncertainty");
}

#[test]
fn a_definitive_host_failure_retains_edits_and_resource_identity() {
    let (mut app, inbox, sent) = pending_host();
    edit(&mut app);
    app.save();
    let id = sent.borrow()[0].id.clone();
    inbox.lock().unwrap().push(crate::InboxEvent::HostSaveFailed { id, error: "permission denied".into(), uncertain: false });
    app.drain_inbox();
    assert!(app.session.doc().unwrap().is_dirty());
    assert_eq!(path(&app), None);
    assert!(app.pending_host_saves.is_empty());
    assert!(app.run("file.save", json!({})).is_ok());
    assert_eq!(sent.borrow().len(), 2);
}

#[test]
fn close_after_pending_save_closes_only_its_originating_document() {
    let (mut app, inbox, sent) = pending_host();
    edit(&mut app);
    app.save();
    app.close_after_host_save();
    let id = sent.borrow()[0].id.clone();
    app.run("file.new", json!({})).unwrap();
    let other = app.session.doc().unwrap().uid;
    acknowledge(&mut app, &inbox, &id);
    assert_eq!(app.session.documents().len(), 1);
    assert_eq!(app.session.doc().unwrap().uid, other);
    assert_eq!(path(&app), None);
}

#[test]
fn close_after_pending_save_keeps_edits_made_after_dispatch() {
    let (mut app, inbox, sent) = pending_host();
    edit(&mut app);
    app.save();
    app.close_after_host_save();
    let id = sent.borrow()[0].id.clone();
    edit(&mut app);
    acknowledge(&mut app, &inbox, &id);
    assert_eq!(app.session.documents().len(), 1);
    assert!(app.session.doc().unwrap().is_dirty());
}

#[test]
fn a_late_save_result_cannot_close_a_reopened_save_as_view() {
    let (mut app, inbox, sent) = pending_host();
    edit(&mut app);
    app.open_backstage(crate::backstage::Page::SaveAs);
    app.save();
    let id = sent.borrow()[0].id.clone();
    app.close_backstage();
    app.open_backstage(crate::backstage::Page::SaveAs);
    acknowledge(&mut app, &inbox, &id);
    assert!(!app.session.doc().unwrap().is_dirty());
    assert_eq!(app.backstage.as_ref().map(|view| view.page), Some(crate::backstage::Page::SaveAs));
}

#[test]
fn inspection_exposes_the_real_pending_save_target_and_uncertainty() {
    let (mut app, _, sent) = pending_host();
    edit(&mut app);
    app.save();
    let context = sent.borrow()[0].clone();
    let inspect = crate::control::inspect(&app, &egui::Context::default());
    assert_eq!(inspect["pendingSaves"][&context.id]["documentId"], context.document.to_string());
    assert_eq!(inspect["pendingSaves"][&context.id]["revision"], context.revision.to_string());
    assert_eq!(inspect["pendingSaves"][&context.id]["state"], "pending");
    app.pending_host_saves.get_mut(&context.id).unwrap().started = web_time::Instant::now() - std::time::Duration::from_secs(121);
    app.expire_host_saves();
    let inspect = crate::control::inspect(&app, &egui::Context::default());
    assert_eq!(inspect["pendingSaves"][&context.id]["state"], "unknown");
}
