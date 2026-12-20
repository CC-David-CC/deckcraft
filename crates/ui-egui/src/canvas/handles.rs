//! Selection decoration; engine pointer gestures own every document edit.

use craft::behavior::geometry::quad::{BoxAllow, BoxRules, BoxState};
use craft::behavior::kurbo::{Point, Rect};
use craft::draw::ui::transform::TransformReach;
use craft::draw::ui::{AdjustHandles, BoxLook, RotateZone, TransformBox};
use craft::ui::canvas::CanvasSpace;
use craft::ui::contract::{Bind, Props as _, Show as _};
use craft::ui::primitives::{Draw, HandleShape, PaintShape, StrokeWidth};
use craft::ui::style::{Flags, State, StateSet, StyleCx};

use crate::SlideApp;

/// Shows selection controls and table-cell highlights in the canvas's current view.
pub(crate) fn show(app: &mut SlideApp, ui: &mut egui::Ui, space: &CanvasSpace) {
    if app.anim_preview_active() {
        return;
    }
    let Some(st) = app.session.active() else { return };
    let editing = st.selection.text.as_ref();
    for id in &st.selection.shapes {
        let Some(sh) = st.shape(*id) else { continue };
        let x = deckcraft_engine::cmd::xfrm_of(&st.doc, &st.selection, sh);
        let a = x.affine();
        if sh.is_line() {
            let glued = match &sh.kind {
                deckcraft_model::ShapeKind::Connector { start, end, .. } => [start.is_some(), end.is_some()],
                _ => [false, false],
            };
            space.paint_overlay(ui, |draw, style| {
                for (point, glued) in [Point::ZERO, Point::new(x.w, x.h)].into_iter().zip(glued) {
                    paint_handle(draw, style, HandleShape::Circle, space.view.to_screen(a * point), glued, sh.locked);
                }
            });
            continue;
        }
        if app.session.tool.editing_points(st) == Some(sh.id) {
            space.paint_overlay(ui, |draw, style| {
                let line = draw.role(|c| c.overlay.line);
                if let Some((path, index)) = app.session.tool.edit_vertex
                    && let Some((hin, hout, vertex)) = deckcraft_engine::cmd::points::slide_handles(&st.doc, &st.selection, sh, path, index)
                {
                    for h in [hin, hout].into_iter().flatten() {
                        let at = space.view.to_screen(h);
                        draw.stroke(&PaintShape::Path(vec![space.view.to_screen(vertex), at]), StrokeWidth::Thin, line);
                        paint_handle(draw, style, HandleShape::Square, at, false, sh.locked);
                    }
                }
                for (path, vertices) in deckcraft_engine::cmd::points::slide_vertices(&st.doc, &st.selection, sh).into_iter().enumerate() {
                    for (index, point) in vertices.into_iter().enumerate() {
                        let selected = app.session.tool.edit_vertex == Some((path, index));
                        paint_handle(draw, style, HandleShape::Square, space.view.to_screen(point), selected, sh.locked);
                    }
                }
            });
            continue;
        }
        let Some((_, control)) = selection_box(st, sh) else { continue };
        control.id(ui.scope_id().with(("selection", *id))).show_at(ui, space.view.rect);
        if !sh.locked {
            let geometry = deckcraft_render::shape_geometry(sh, x.w, x.h);
            let mut points: Vec<Point> = geometry.handles.iter().map(|h| a * h.pos).collect();
            points.extend(deckcraft_engine::tools::wordart_handles(&st.doc, &st.selection, sh, x.w, x.h).into_iter().map(|h| a * h.pos));
            AdjustHandles::new("Adjustment points", &points).id(ui.scope_id().with(("adjustment_points", *id))).show_at(ui, space.view.rect);
        }
    }
    space.paint_overlay(ui, |draw, _| {
        if let Some(ts) = editing
            && let (Some((row, column)), Some(sh)) = (ts.cell, st.shape(ts.shape))
            && let Some(frame) = deckcraft_engine::cmd::table::table_frame(st, sh)
            && let Some(cell) = frame.cell_rect(row, column)
        {
            let points = BoxState::from_rect(cell).quad.map(|p| space.view.to_screen(frame.affine * p));
            draw.stroke(&PaintShape::Polygon(points.to_vec()), StrokeWidth::Medium, draw.role(|c| c.accent.solid));
        }
        if let Some((id, ..)) = st.selection.cells
            && editing.is_none()
            && let Some(sh) = st.shape(id)
            && let deckcraft_model::ShapeKind::Table(table) = &sh.kind
            && let Some(frame) = deckcraft_engine::cmd::table::table_frame(st, sh)
        {
            use deckcraft_engine::cmd::table::{in_range, selected_range};
            let range = selected_range(st.selection.cells, id, table);
            for (_, _, cell) in frame.cells.iter().filter(|(r, c, _)| range.is_some() && in_range(range, *r, *c)) {
                let points = BoxState::from_rect(*cell).quad.map(|p| space.view.to_screen(frame.affine * p));
                draw.fill(&PaintShape::Polygon(points.to_vec()), draw.role(|c| c.state.text_selection));
            }
        }
    });
}

fn editing_shape(st: &deckcraft_engine::DocState, sh: &deckcraft_model::Shape) -> bool {
    st.selection.text.as_ref().is_some_and(|e| e.shape == sh.id && !e.notes)
}

/// Builds the displayed selection box and its state for canonical transform hit queries.
pub(super) fn selection_box(st: &deckcraft_engine::DocState, sh: &deckcraft_model::Shape) -> Option<(BoxState, TransformBox<'static>)> {
    let editing = editing_shape(st, sh);
    if sh.is_line() || (editing && st.selection.shapes.len() != 1) {
        return None;
    }
    let x = deckcraft_engine::cmd::xfrm_of(&st.doc, &st.selection, sh);
    let a = x.affine();
    let start = Rect::new(0.0, 0.0, x.w, x.h);
    let state = BoxState::new(BoxState::from_rect(start).quad.map(|q| a * q), a * start.center());
    let rules = BoxRules::default().with_allow(BoxAllow::new(!sh.locked && !editing, false, false));
    // Shown boxes declare no gesture parts: the engine is the sole owner of transforms.
    let control = TransformBox::new(tl!("Selection"), Bind::given(state), start, 0.0)
        .reach(TransformReach::Shown)
        .rotate_zone(if editing { RotateZone::Band } else { RotateZone::Handle })
        .look(if editing { BoxLook::DocumentEditing } else { BoxLook::Document })
        .reference_point(false)
        .rules(rules)
        .enabled(!sh.locked);
    Some((state, control))
}

/// Paints engine-owned points with the selection box's handle look and state.
pub(super) fn paint_handle(draw: &Draw<'_>, style: &StyleCx<'_>, shape: HandleShape, at: egui::Pos2, selected: bool, locked: bool) {
    let look = BoxLook::Document.handle_look(style);
    let mut state = StateSet::default();
    state.flags.set(Flags::SELECTED, selected);
    if locked {
        state.state = State::Disabled;
    }
    // PLAN: assumed Draw::handle(&self, look: &HandleLook, shape: HandleShape, center: egui::Pos2, state: &StateSet) (canvas-w4)
    draw.handle(&look, shape, at, &state);
}

/// Paint only on the editor canvas. This layer has no input region and never
/// enters the presentation renderer, print, thumbnails or saved content.
pub(super) fn agent(app: &mut SlideApp, ui: &egui::Ui, space: &CanvasSpace) {
    app.session.refresh_agent();
    let Some((st, pointer)) = app.session.agent_view() else {
        return;
    };
    if app.session.active().is_none_or(|d| d.selection.slide != st.selection.slide || d.selection.target != st.selection.target) {
        return;
    }
    let paint = ui.painter();
    let color = ui.visuals().hyperlink_color;
    let line = egui::Stroke::new(2., color);
    let pos = |p: Point| {
        let v = space.view.to_screen(p);
        egui::pos2(v.x, v.y)
    };
    let mut label = None;
    for sh in st.selected_shapes() {
        let x = deckcraft_engine::cmd::xfrm_of(&st.doc, &st.selection, sh);
        let corners = BoxState::from_rect(Rect::new(0., 0., x.w, x.h)).quad.map(|p| pos(x.affine() * p));
        label = Some(corners[0]);
        for i in 0..4 {
            paint.line_segment([corners[i], corners[(i + 1) % 4]], line);
            paint.circle_stroke(corners[i], 3., line);
        }
    }
    if let Some(t) = &st.selection.text
        && let Some((a, b)) = deckcraft_engine::cmd::text::caret_line(st, t)
    {
        paint.line_segment([pos(a), pos(b)], line);
        label = Some(pos(a));
    }
    if let Some((x, y)) = pointer {
        let p = pos(Point::new(x, y));
        paint.circle_stroke(p, 6., line);
        label = label.or(Some(p));
    }
    if let Some(p) = label {
        let galley = paint.layout_no_wrap(crate::i18n::t("Agent").to_owned(), egui::TextStyle::Small.resolve(ui.style()), ui.visuals().text_color());
        let origin = p - egui::vec2(0., galley.size().y + 4.);
        paint.rect_filled(egui::Rect::from_min_size(origin, galley.size()).expand(2.), 2., ui.visuals().panel_fill);
        paint.galley(origin, galley, ui.visuals().text_color());
    }
}
