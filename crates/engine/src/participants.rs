//! Independent controls and selective history for a person and one attached editor.
//! Only the presentation is shared. A historical step is a change from an expected
//! revision to a destination, never permission to replace someone else's edits.
use super::{
    Arc, Clipboard, DocState, EngineError, History, HistoryEntry, Presentation, Result, Selection, Session, Shape, Slide, TextSel, Value,
    clamp_selection, cmd, model, next_uid, shapes_of, tools,
};
use std::collections::{HashMap, HashSet};

fn conflict() -> EngineError {
    EngineError::Other("Another edit overlaps this change. Inspect the current target before continuing.".into())
}

fn change<T: PartialEq + Clone>(from: &T, to: &T, live: &mut T) -> Result<()> {
    if from != to {
        if live != from {
            return Err(conflict());
        }
        live.clone_from(to);
    }
    Ok(())
}

// Membership and order are independent of the contents. Preserve third-party
// insertions. Never infer identity from an array index, title or shape name.
fn sequence<T: Clone + PartialEq, K: Copy + Eq + std::hash::Hash>(
    from: &[T],
    to: &[T],
    live: &mut Vec<T>,
    key: impl Fn(&T) -> K,
    update: impl Fn(&T, &T, &mut T) -> Result<()>,
) -> Result<()> {
    let index = |xs: &[T]| -> Result<HashMap<K, usize>> {
        let m: HashMap<_, _> = xs.iter().enumerate().map(|(i, v)| (key(v), i)).collect();
        if m.len() != xs.len() {
            return Err(conflict());
        }
        Ok(m)
    };
    let before = index(from)?;
    let after = index(to)?;
    let current = index(live)?;
    let mut remove = HashSet::new();
    for a in from {
        let id = key(a);
        if let Some(i) = after.get(&id) {
            let b = &to[*i];
            if a != b {
                update(a, b, &mut live[*current.get(&id).ok_or_else(conflict)?])?;
            }
        } else {
            if current.get(&id).is_none_or(|i| live[*i] != *a) {
                return Err(conflict());
            }
            remove.insert(id);
        }
    }
    live.retain(|v| !remove.contains(&key(v)));
    let old: Vec<_> = from.iter().map(&key).filter(|id| after.contains_key(id)).collect();
    let new: Vec<_> = to.iter().map(&key).filter(|id| before.contains_key(id)).collect();
    if old != new {
        if live.iter().map(&key).ne(old.iter().copied()) {
            return Err(conflict());
        }
        live.sort_by_key(|v| after.get(&key(v)).copied());
    }
    // Walk backwards so an inserted run follows the same surviving neighbour.
    let mut anchor = None;
    for v in to.iter().rev() {
        let id = key(v);
        if before.contains_key(&id) {
            if current.contains_key(&id) {
                anchor = Some(id);
            }
        } else {
            if current.contains_key(&id) {
                return Err(conflict());
            }
            let at = anchor.and_then(|n| live.iter().position(|x| key(x) == n)).unwrap_or(live.len());
            live.insert(at, v.clone());
            anchor = Some(id);
        }
    }
    Ok(())
}

macro_rules! fields {
    ($a:ident,$b:ident,$c:ident, $($field:ident),+ $(,)?) => {
        $(change(&$a.$field,&$b.$field,&mut $c.$field)?;)+
    }
}

// A text splice uses character offsets. Two overlapping replacements have no
// safe inverse. Conservatively reject ambiguous rich-text restructuring.
fn splice(a: &str, b: &str) -> (usize, usize, usize) {
    let head = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let (n, m) = (a.chars().count(), b.chars().count());
    let tail = a.chars().rev().zip(b.chars().rev()).take(n.min(m) - head).take_while(|(x, y)| x == y).count();
    (head, n - tail, m - tail)
}

fn merge_string(a: &str, b: &str, c: &mut String) -> Result<()> {
    if a == b {
        return Ok(());
    }
    if a == c {
        *c = b.to_owned();
        return Ok(());
    }
    let (l, r, end) = splice(a, b);
    let (start, last, after) = splice(a, c);
    if l == start || (l < last && r > start) {
        return Err(conflict());
    }
    let offset = if last <= l { after as isize - last as isize } else { 0 };
    let at = l.saturating_add_signed(offset);
    let until = r.saturating_add_signed(offset);
    *c = c.chars().take(at).chain(b.chars().skip(l).take(end - l)).chain(c.chars().skip(until)).collect();
    Ok(())
}

fn text(a: &model::TextBody, b: &model::TextBody, c: &mut model::TextBody) -> Result<()> {
    if a == b || a == c {
        return change(a, b, c);
    }
    if a.paragraphs.len() != b.paragraphs.len() || a.paragraphs.len() != c.paragraphs.len() {
        return Err(conflict());
    }
    let mut x = a.clone();
    let mut y = b.clone();
    x.paragraphs.clear();
    y.paragraphs.clear();
    if x != y {
        return Err(conflict());
    }
    for ((x, y), z) in a.paragraphs.iter().zip(&b.paragraphs).zip(&mut c.paragraphs) {
        if x == y || x == z {
            change(x, y, z)?;
            continue;
        }
        fields!(x, y, z, level, props, def_props, end_props);
        if x.runs.len() != y.runs.len() || x.runs.len() != z.runs.len() {
            return Err(conflict());
        }
        for ((r, s), t) in x.runs.iter().zip(&y.runs).zip(&mut z.runs) {
            fields!(r, s, t, kind, props);
            merge_string(&r.text, &s.text, &mut t.text)?;
        }
    }
    Ok(())
}

fn shape(a: &Shape, b: &Shape, c: &mut Shape) -> Result<()> {
    if a == c {
        return change(a, b, c);
    }
    fields!(
        a, b, c, id, name, xfrm, kind, geom, ph, fill, line, effects, style, hidden, locked, text_box, descr, title, decorative, click, hover, tags,
        raw_ext, diagram
    );
    match (&a.text, &b.text, &mut c.text) {
        (Some(x), Some(y), Some(z)) => text(x, y, z),
        (x, y, z) => change(x, y, z),
    }
}

fn slide(a: &Arc<Slide>, b: &Arc<Slide>, live: &mut Arc<Slide>) -> Result<()> {
    if Arc::ptr_eq(a, live) || a == live {
        *live = b.clone();
        return Ok(());
    }
    let c = Arc::make_mut(live);
    fields!(
        a,
        b,
        c,
        id,
        layout,
        name,
        background,
        hidden,
        show_master_shapes,
        transition,
        animations,
        has_notes_slide,
        comments,
        color_map,
        tags,
        raw_ext
    );
    text(&a.notes, &b.notes, &mut c.notes)?;
    if a.shapes != b.shapes {
        sequence(&a.shapes, &b.shapes, &mut c.shapes, |s| s.id, shape)?;
    }
    Ok(())
}

pub(crate) fn project(from: &Arc<Presentation>, to: &Arc<Presentation>, live: &Arc<Presentation>) -> Result<Arc<Presentation>> {
    if Arc::ptr_eq(from, to) {
        return Ok(live.clone());
    }
    if Arc::ptr_eq(from, live) && to.next_id >= live.next_id {
        return Ok(to.clone());
    }
    let mut result = (**live).clone();
    fields!(
        from,
        to,
        result,
        slide_size,
        notes_size,
        masters,
        notes_master,
        handout_master,
        sections,
        custom_shows,
        show,
        header_footer,
        props,
        default_text_style,
        first_slide_number,
        embedded_fonts,
        table_styles,
        tags,
        kept_parts,
        guides,
        raw_ext
    );
    if from.media != to.media {
        sequence(&from.media, &to.media, &mut result.media, |m| m.id, change)?;
    }
    sequence(&from.slides, &to.slides, &mut result.slides, |s| s.id, slide)?;
    // Do not recycle ids referenced by either participant's redo stack.
    result.next_id = result.next_id.max(to.next_id);
    Ok(Arc::new(result))
}

impl DocState {
    pub fn latest_human_edit(&self) -> Option<Value> {
        let i = self.history.undo.iter().rposition(|e| e.author == 0)?;
        Some(serde_json::json!({"label":self.history.undo[i].label,"editId":format!("{}-{}-{}",self.uid,self.revision,i)}))
    }
    pub fn shared_history(&self) -> bool {
        self.shared_undo
    }
    pub(crate) fn step_index(&self, redo: bool, everyone: bool) -> Option<usize> {
        let list = if redo { &self.history.redo } else { &self.history.undo };
        list.iter().rposition(|e| everyone || self.shared_undo || if redo { e.undone_by == self.actor } else { e.author == self.actor })
    }
    pub fn history_step(&self, redo: bool, everyone: bool) -> Option<&HistoryEntry> {
        let i = self.step_index(redo, everyone)?;
        if redo { self.history.redo.get(i) } else { self.history.undo.get(i) }
    }
}
impl HistoryEntry {
    pub fn by_agent(&self) -> bool {
        self.author != 0
    }
}
fn body<'a>(doc: &'a Presentation, sel: &Selection, t: &TextSel) -> Option<&'a model::TextBody> {
    if t.notes {
        return doc.slides.get(sel.slide).map(|s| &s.notes);
    }
    let sh = model::find_shape(shapes_of(doc, sel), t.shape)?;
    if let (Some((row, col)), model::ShapeKind::Table(table)) = (t.cell, &sh.kind) {
        return table.cell(row, col).map(|c| &c.text);
    }
    sh.text.as_ref()
}

pub(crate) fn repair(before: &Presentation, st: &mut DocState) {
    let original = st.selection.clone();
    if let Some(index) = before.slides.get(original.slide).and_then(|s| st.doc.slide_index(s.id)) {
        st.selection.slide = index;
    } else {
        st.selection = Selection { slide: original.slide, ..Default::default() };
    }
    clamp_selection(st);
    if let Some((id, _, _)) = st.selection.cells
        && st.shape(id).is_none()
    {
        st.selection.cells = None;
    }
    if let Some(mut t) = st.selection.text.take()
        && let (Some(a), Some(b)) = (body(before, &original, &t), body(&st.doc, &st.selection, &t))
    {
        if a != b {
            let (l, r, end) = splice(&a.text(), &b.text());
            let map = |pos| {
                let old = cmd::text::flat_offset(a, pos).unwrap_or(0);
                let new = if old <= l {
                    old
                } else if old < r {
                    end
                } else {
                    old - r + end
                };
                cmd::text::flat_pos(b, new).unwrap_or_default()
            };
            t.caret = map(t.caret);
            t.anchor = map(t.anchor);
            t.line_end = None;
        }
        st.selection.text = Some(t);
    }
}

pub(super) struct Peer {
    owner: String,
    actor: u64,
    state: DocState,
    tool: tools::ToolState,
    point: Option<(f64, f64)>,
    clipboard: Clipboard,
}

fn protect(old: &DocState, new: &Arc<Presentation>, notes: Option<usize>) -> Result<()> {
    if let Some(i) = notes {
        let previous = old.doc.slides.get(i).ok_or_else(conflict)?;
        if new.slides.get(i).is_none_or(|s| s.id != previous.id || s.notes != previous.notes) {
            return Err(conflict());
        }
    }
    let mut sel = old.selection.clone();
    let Some(slide) = old.current_slide() else { return Ok(()) };
    let Some(i) = new.slide_index(slide.id) else {
        return if sel.text.is_some() || old.interaction.is_some() { Err(conflict()) } else { Ok(()) };
    };
    sel.slide = i;
    if old.interaction.is_some()
        && (i != old.selection.slide || sel.shapes.iter().any(|&id| old.shape(id) != model::find_shape(shapes_of(new, &sel), id)))
    {
        return Err(conflict());
    }
    if let Some(t) = &sel.text {
        let a = cmd::text::body_of(old, t).ok_or_else(conflict)?;
        let b = body(new, &sel, t).ok_or_else(conflict)?;
        if a != b {
            if old.composition.is_some() {
                return Err(conflict());
            }
            let (lo, hi) = t.ordered();
            let l = cmd::text::flat_offset(a, lo).ok_or_else(conflict)?;
            let r = cmd::text::flat_offset(a, hi).ok_or_else(conflict)?;
            let (x, y, _) = splice(&a.text(), &b.text());
            if x <= r && y >= l {
                return Err(conflict());
            }
        }
    }
    Ok(())
}

fn rebase(old: &Arc<Presentation>, new: &Arc<Presentation>, dst: &mut DocState) -> Result<()> {
    if let Some(i) = &mut dst.interaction {
        i.doc = project(old, new, &i.doc)?;
    }
    if let Some(c) = &mut dst.composition {
        c.before = project(old, new, &c.before)?;
    }
    dst.doc = new.clone();
    repair(old, dst);
    dst.notes_run = None;
    dst.notes_before = None;
    dst.last_duplicate = None;
    dst.auto_list = None;
    Ok(())
}

impl Session {
    pub fn release_agent(&mut self, owner: &str) {
        if self.peer.as_ref().is_some_and(|p| p.owner == owner) {
            self.peer = None;
        }
    }
    pub fn agent_view(&self) -> Option<(&DocState, Option<(f64, f64)>)> {
        let p = self.peer.as_ref()?;
        (self.active()?.uid == p.state.uid).then_some((&p.state, p.point))
    }
    pub fn refresh_agent(&mut self) {
        let Some(st) = self.active.and_then(|i| self.docs.get(i)) else { return };
        if let Some(p) = self.peer.as_mut()
            && !Arc::ptr_eq(&st.doc, &p.state.doc)
        {
            let before = std::mem::replace(&mut p.state.doc, st.doc.clone());
            repair(&before, &mut p.state);
            p.state.revision = st.revision;
        }
    }
    /// Stage a complete MCP operation away from the host's UI, clipboard, keyboard
    /// and composition. Only publish after validation, including cancellation bases.
    pub fn agent_action(
        &mut self,
        owner: &str,
        pending_notes: Option<usize>,
        point: Option<(f64, f64)>,
        run: impl FnOnce(&mut Session) -> std::result::Result<Value, String>,
    ) -> std::result::Result<Value, String> {
        if owner.is_empty() {
            return Err("Missing editor identity.".into());
        }
        self.refresh_agent();
        let live = self.active().ok_or("No presentation open.")?;
        let previous = self.peer.as_ref().filter(|p| p.owner == owner && p.state.uid == live.uid);
        let actor = previous.map_or_else(next_uid, |p| p.actor);
        let mut staged = Session::new();
        let mut state = live.clone();
        state.actor = actor;
        state.participants = true;
        state.selection =
            previous.map(|p| p.state.selection.clone()).unwrap_or_else(|| Selection { slide: live.selection.slide, ..Default::default() });
        state.interaction = None;
        state.composition = None;
        state.notes_run = None;
        state.notes_before = None;
        state.last_duplicate = None;
        state.autocorrected = None;
        state.auto_list = None;
        staged.add_document(state);
        if let Some(peer) = previous {
            staged.tool = peer.tool.clone();
            staged.clipboard = peer.clipboard.clone();
        }
        let result = run(&mut staged)?;
        if result["isError"] == true {
            return Ok(result);
        }
        let mut state = staged.docs.pop().ok_or("Document closed.")?;
        if state.uid != live.uid || state.interaction.is_some() || staged.tool.dragging() || state.composition.is_some() {
            return Err("Use a complete gesture on the attached document.".into());
        }
        let old = live.doc.clone();
        let new = state.doc.clone();
        let point = point.or_else(|| previous.filter(|p| p.state.selection.slide == state.selection.slide).and_then(|p| p.point));
        let mut committed = live.clone();
        committed.participants = true;
        if !Arc::ptr_eq(&old, &new) {
            protect(live, &new, pending_notes).map_err(|e| e.to_string())?;
            rebase(&old, &new, &mut committed).map_err(|e| e.to_string())?;
            committed.revision = live.revision.wrapping_add(1);
            committed.history = std::mem::take(&mut state.history);
            // Rebase the human's Escape boundary as well. Its historical snapshot
            // must retain any interleaved agent undo/redo and authored operations.
            if let Some(boundary) = &mut self.text_edit_session {
                let mut base = (*boundary.before).clone();
                let earlier = base.doc.clone();
                let updated = project(&old, &new, &earlier).map_err(|e| e.to_string())?;
                rebase(&earlier, &updated, &mut base).map_err(|e| e.to_string())?;
                // Keep pre-typing edits in their original order. Entries recorded
                // after this boundary by the person belong to the cancelled input.
                let existed = |entry: &HistoryEntry| base.history.undo.iter().any(|old| Arc::ptr_eq(&old.doc, &entry.doc));
                base.history.undo = committed.history.undo.iter().filter(|e| e.author != 0 || existed(e)).cloned().collect();
                // Human typing drops the person's redo entries. Restore those
                // on Escape, retaining any changes to the agent's redo stack.
                let now = &committed.history.redo;
                base.history.redo.retain(|e| e.author == 0 || now.iter().any(|r| Arc::ptr_eq(&r.doc, &e.doc)));
                for entry in now {
                    if !base.history.redo.iter().any(|r| Arc::ptr_eq(&r.doc, &entry.doc)) {
                        base.history.redo.push(entry.clone());
                    }
                }
                base.history.costs.extend(committed.history.costs.clone());
                boundary.before = Arc::new(base);
                boundary.latest = new;
                boundary.target.1 = committed.selection.slide;
            }
        }
        state.history = History::default();
        *self.active_mut().ok_or("Document closed.")? = committed;
        self.peer = Some(Box::new(Peer { owner: owner.to_owned(), actor, state, tool: staged.tool, point, clipboard: staged.clipboard }));
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::{HistoryEntry, Session, Value};
    use crate::ToolKind;
    use crate::tools::{Mods, PointerEvent, PointerKind};
    use serde_json::json;

    fn agent(s: &mut Session, cmd: &str, args: Value) -> std::result::Result<Value, String> {
        s.agent_action("linked", None, None, |peer| peer.execute(cmd, &args).map_err(|e| e.to_string()))
    }
    fn notes(s: &Session) -> String {
        s.doc().unwrap().doc.slides[0].notes.text()
    }
    fn count(s: &Session) -> usize {
        s.doc().unwrap().doc.slides[0].shapes.len()
    }

    #[test]
    fn separate_and_shared_history_preserve_the_other_edit() {
        let mut s = Session::with_new();
        let slide = s.doc().unwrap().doc.slides[0].id;
        let n = count(&s);
        s.execute("slide.notes", &json!({"slideId":slide,"text":"Human"})).unwrap();
        let stale = s.doc().unwrap().latest_human_edit().unwrap();
        let mine = s.doc().unwrap().selection.clone();
        agent(&mut s, "shape.insert", json!({"preset":"rect","rect":[100,100,80,40],"text":"Agent"})).unwrap();
        assert_eq!(s.doc().unwrap().selection, mine);
        assert_eq!(count(&s), n + 1);
        assert!(agent(&mut s, "edit.undoHuman", stale).is_err());
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!((count(&s), notes(&s)), (n + 1, String::new()));
        agent(&mut s, "edit.undo", json!({})).unwrap();
        assert_eq!(count(&s), n);
        s.execute("edit.redo", &json!({})).unwrap();
        assert_eq!((count(&s), notes(&s)), (n, "Human".into()));
        agent(&mut s, "edit.redo", json!({})).unwrap();
        assert_eq!(count(&s), n + 1);
        assert!(agent(&mut s, "edit.historyMode", json!({"shared":true})).is_err());
        s.execute("edit.historyMode", &json!({"shared":true})).unwrap();
        assert_eq!(s.execute("edit.undo", &json!({})).unwrap()["author"], "agent");
        assert_eq!(count(&s), n);
        s.execute("edit.historyMode", &json!({"shared":false})).unwrap();
        s.execute("edit.redo", &json!({})).unwrap();
        let target = s.doc().unwrap().latest_human_edit().unwrap();
        agent(&mut s, "edit.undoHuman", target.clone()).unwrap();
        assert!(agent(&mut s, "edit.undoHuman", target).is_err());
        assert_eq!((count(&s), notes(&s)), (n + 1, String::new()));
        s.execute("edit.redo", &json!({})).unwrap();
        assert_eq!((count(&s), notes(&s)), (n + 1, "Human".into()));
    }

    #[test]
    fn pending_notes_and_conflicting_undo_do_not_discard_edits() {
        let mut s = Session::with_new();
        let slide = s.doc().unwrap().doc.slides[0].id;
        s.execute("slide.notes", &json!({"slideId":slide,"text":"Human"})).unwrap();
        let update = json!({"slideId":slide,"text":"Agent"});
        assert!(s.agent_action("linked", Some(0), None, |peer| peer.execute("slide.notes", &update).map_err(|e| e.to_string())).is_err());
        assert_eq!(notes(&s), "Human");
        agent(&mut s, "slide.notes", update).unwrap();
        let rev = s.doc().unwrap().revision;
        assert!(s.execute("edit.undo", &json!({})).is_err());
        assert_eq!(s.doc().unwrap().revision, rev);
        assert_eq!(notes(&s), "Agent");
        agent(&mut s, "edit.undo", json!({})).unwrap();
        assert_eq!(notes(&s), "Human");
        s.execute("edit.undo", &json!({})).unwrap();
        assert!(notes(&s).is_empty());
    }

    #[test]
    fn cancelling_a_human_resize_retains_agent_notes() {
        let mut s = Session::with_new();
        let slide = s.doc().unwrap().doc.slides[0].id;
        let ev = |kind, x, y| PointerEvent { kind, x, y, mods: Mods::default(), tol: 3.0, pressure: None };
        let id = s.execute("shape.insert", &json!({"preset":"rect","rect":[100,100,100,80]})).unwrap()["id"].clone();
        let width = |s: &mut Session| s.execute("shape.inspect", &json!({"id":id})).unwrap()["box"]["w"].clone();
        s.set_tool(ToolKind::Select);
        s.execute("edit.select", &json!({"ids":[id]})).unwrap();
        let before = width(&mut s);
        s.pointer(ev(PointerKind::Down, 200., 180.)).unwrap();
        s.pointer(ev(PointerKind::Drag, 250., 200.)).unwrap();
        assert_ne!(width(&mut s), before);
        agent(&mut s, "slide.notes", json!({"slideId":slide,"text":"Agent"})).unwrap();
        s.cancel_drag();
        assert_eq!(width(&mut s), before);
        assert_eq!(notes(&s), "Agent");
        agent(&mut s, "edit.undo", json!({})).unwrap();
        assert_eq!(width(&mut s), before);
        assert!(notes(&s).is_empty());
    }

    #[test]
    fn escape_in_human_text_retains_agent_changes_and_order() {
        let mut s = Session::with_new();
        let slide = s.doc().unwrap().doc.slides[0].id;
        let title = s.doc().unwrap().doc.slides[0].shapes[0].id.0;
        agent(&mut s, "slide.notes", json!({"slideId":slide,"text":"One"})).unwrap();
        s.execute("text.set", &json!({"id":title,"text":"Title"})).unwrap();
        s.execute("text.edit", &json!({"id":title})).unwrap();
        s.replace_text_range(5..5, " draft", crate::TextReplaceKind::Typed).unwrap();
        agent(&mut s, "slide.notes", json!({"slideId":slide,"text":"Two"})).unwrap();
        s.finish_text_edit_session(true).unwrap();
        assert_eq!(notes(&s), "Two");
        assert_eq!(s.doc().unwrap().doc.slides[0].shapes[0].text.as_ref().unwrap().text(), "Title");
        let authors = s.doc().unwrap().history.undo.iter().map(HistoryEntry::by_agent).collect::<Vec<_>>();
        assert_eq!(authors, [true, false, true]);
    }
}
