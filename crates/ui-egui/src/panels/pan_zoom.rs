//! The Pan and zoom panel: the current page whole, with a frame around the part the window shows.
//! A click or drag on the page moves the window there; with the page focused the arrow keys pan
//! and + and − zoom. Dragging past the picture, or an arrow key at the page's edge, turns to the
//! next or previous page. Zoom goes through the Zoom commands, and panning changes only the view.

use craft::host::queue::Priority;
use craft::ui::buttons::Button;
use craft::ui::contract::{Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::primitives::textures::{TextureState, ThumbRequest, ThumbnailOptions, Thumbnails};
use egui::accesskit::Role;
use egui::{Color32, CornerRadius, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::right::PanelResult;
use crate::PdfCraftApp;

/// The longest side of the page picture, in logical points.
const SIDE: f32 = 320.0;
/// How far an arrow key moves the window, as a part of what it shows.
const KEY_STEP: f32 = 0.25;

/// How far past the picture a drag goes before it turns the page, in logical points.
const TURN_MARGIN: f32 = 24.0;

/// A page turn on its way: the page view turns in its next pass, and the window is then put at
/// the edge of the new page it came in by.
#[derive(Clone, Copy)]
pub(crate) struct Turn {
    from: usize,
    forward: bool,
    x: f32,
    /// The picture had the keyboard, which turning a page takes from it.
    focus: bool,
    /// Zero until the new page is showing, then the passes left to hold on to the keyboard.
    settle: u8,
}

/// The passes after a page turn in which the picture keeps asking for the keyboard.
const SETTLE_PASSES: u8 = 4;

/// The page picture's widget, which holds the keyboard.
fn picture_id() -> egui::Id {
    egui::Id::unique("pan-zoom-picture")
}

/// Keeps a key press for the panel while its page picture has the keyboard: the page view reads
/// its own arrow and zoom keys before the panel is drawn. `false` leaves the key alone.
pub(crate) fn view_key(app: &mut PdfCraftApp, ctx: &egui::Context, key: Key, modifiers: Modifiers) -> bool {
    let ours = matches!(key, Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Plus | Key::Equals | Key::Minus);
    if !ours || !(modifiers.is_none() || modifiers.shift_only()) || app.modal_open() || app.palette_open {
        return false;
    }
    if !ctx.memory(|m| m.has_focus(picture_id())) {
        return false;
    }
    app.pan_zoom_keys.push(key);
    true
}

pub(super) fn body(app: &mut PdfCraftApp, ui: &mut Ui) -> PanelResult {
    let mut result = PanelResult::default();
    let keys = std::mem::take(&mut app.pan_zoom_keys);
    let Some((index, id)) = app.active_ids() else { return result };
    let Some(doc) = app.session.get(id) else { return result };
    let Some(view) = app.views.get_mut(index) else { return result };
    let page = view.current();
    if let Some(mut turn) = app.pan_zoom_turn.take() {
        // The page view takes the keyboard when it turns, and for a pass or two after, so the
        // picture asks for it back until the turn has settled.
        if turn.focus {
            ui.memory_mut(|m| m.request_focus(picture_id()));
        }
        if turn.settle == 0 && turn.from != page {
            view.land_on(turn.forward, turn.x, &doc.info);
            turn.settle = SETTLE_PASSES;
            app.pan_zoom_turn = Some(turn);
        } else if turn.settle > 1 {
            turn.settle -= 1;
            app.pan_zoom_turn = Some(turn);
        }
        ui.ctx().request_repaint();
    }
    let Some(info) = doc.info.pages.get(page) else { return result };
    if view.organize {
        Text::new(tl!("The page grid is showing.")).show(ui);
        return result;
    }
    let label = crate::i18n::fmt(tl!("Page {n}"), &[("n", &view.current_page_label(Some(info.label.as_str())))]);
    Text::new(label.clone()).show(ui);

    // The page as the view turns it, fitted in the panel.
    let (w, h) = if view.view.rotation % 180 == 90 { (info.height, info.width) } else { (info.width, info.height) };
    let longest = ui.available_width().clamp(40.0, SIDE);
    let scale = longest / w.max(h).max(1.0);
    let size = vec2((w * scale).max(1.0), (h * scale).max(1.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = ui.interact(rect, picture_id(), Sense::click_and_drag());
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }

    let source = crate::canvas::pictures::DocPages::new(&app.session, id).rotated(view.view.rotation).revisions(&view.revisions);
    let request = ThumbRequest::for_cell(SIDE, ui.ctx().pixels_per_point());
    let store = Thumbnails::<usize>::in_context(ui.ctx(), "pan-zoom-preview", ThumbnailOptions::new().max_side(request.side));
    let state = store.state(ui.ctx(), &source, &page, &request, Priority::VISIBLE);
    ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::WHITE);
    let picture = match &state {
        TextureState::Ready(texture) => Some(texture.sized()),
        other => other.shown().map(|texture| texture.sized()),
    };
    if let Some(picture) = picture {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(picture.id, rect, uv, Color32::WHITE);
    }

    let shown = view.visible_fraction();
    if let Some(shown) = shown {
        let frame = Rect::from_min_max(
            pos2(rect.left() + shown.left() * rect.width(), rect.top() + shown.top() * rect.height()),
            pos2(rect.left() + shown.right() * rect.width(), rect.top() + shown.bottom() * rect.height()),
        );
        // Dark under light: the frame shows on any page, whatever the theme.
        ui.painter().rect_stroke(frame, CornerRadius::ZERO, Stroke::new(4.0, Color32::BLACK), StrokeKind::Inside);
        ui.painter().rect_stroke(frame.shrink(1.0), CornerRadius::ZERO, Stroke::new(2.0, Color32::from_rgb(255, 200, 0)), StrokeKind::Inside);
    }

    let percent = |v: f32| format!("{:.0}", f64::from(v) * 100.0);
    let value = shown.map(|s| {
        crate::i18n::fmt(
            tl!("Showing {left}% to {right}% across, {top}% to {bottom}% down"),
            &[("left", &percent(s.left())), ("right", &percent(s.right())), ("top", &percent(s.top())), ("bottom", &percent(s.bottom()))],
        )
    });
    response.widget_info(|| egui::WidgetInfo {
        label: Some(format!("{}, {label}", tl!("Page overview"))),
        current_text_value: value.clone(),
        ..egui::WidgetInfo::new(Role::Image)
    });

    let mut to: Option<(f32, f32)> = None;
    let mut turn: Option<bool> = None;
    if !ui.input(|i| i.pointer.primary_down()) {
        app.pan_zoom_turned = false;
    }
    if let Some(shown) = shown {
        let now = shown.center();
        let at = |p: Pos2| ((p.x - rect.left()) / rect.width(), (p.y - rect.top()) / rect.height());
        if (response.clicked() || response.dragged())
            && let Some(p) = response.interact_pointer_pos()
        {
            // Past the picture is past the page: one page a drag.
            let outside = rect.expand(TURN_MARGIN);
            if response.dragged() && !outside.contains(p) {
                if !app.pan_zoom_turned {
                    turn = Some(p.y > outside.bottom() || (p.y >= outside.top() && p.x > outside.right()));
                }
                app.pan_zoom_turned = true;
            } else if !app.pan_zoom_turned {
                to = Some(at(p));
            }
        }
        if response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(response.id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() });
            });
            let count = |key| keys.iter().filter(|&&k| k == key).count() as f32;
            let (dx, dy) = (count(Key::ArrowRight) - count(Key::ArrowLeft), count(Key::ArrowDown) - count(Key::ArrowUp));
            // An arrow pressed at the edge it points to turns the page.
            const EDGE: f32 = 0.005;
            if (dy > 0.0 && shown.bottom() >= 1.0 - EDGE) || (dy == 0.0 && dx > 0.0 && shown.right() >= 1.0 - EDGE) {
                turn = Some(true);
            } else if (dy < 0.0 && shown.top() <= EDGE) || (dy == 0.0 && dx < 0.0 && shown.left() <= EDGE) {
                turn = Some(false);
            } else if dx != 0.0 || dy != 0.0 {
                to = Some((now.x + dx * shown.width() * KEY_STEP, now.y + dy * shown.height() * KEY_STEP));
            }
            if count(Key::Plus) + count(Key::Equals) > 0.0 {
                result.command = Some("view.zoom.in");
            }
            if count(Key::Minus) > 0.0 {
                result.command = Some("view.zoom.out");
            }
        }
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::ZERO, ui.visuals().selection.stroke, StrokeKind::Outside);
    }
    if let Some(forward) = turn {
        app.pan_zoom_turn = Some(Turn { from: page, forward, x: shown.map_or(0.5, |s| s.center().x), focus: response.has_focus(), settle: 0 });
        view.step_page(forward);
        ui.ctx().request_repaint();
    } else if let Some((x, y)) = to {
        view.pan_to(x, y, &doc.info);
        ui.ctx().request_repaint();
    }

    Row::new().show(ui, |ui, _| {
        if Button::new(tl!("Zoom out")).show(ui).clicked() {
            result.command = Some("view.zoom.out");
        }
        if Button::new(tl!("Zoom in")).show(ui).clicked() {
            result.command = Some("view.zoom.in");
        }
    });
    Text::new(format!("{:.0}%", view.zoom() * 100.0)).show(ui);
    result
}
