use crate::{art::*, language::Language};
use eframe::egui::{viewport::ResizeDirection, *};
use egui_phosphor::regular as icon;

// Let the compositor perform moves, snapping and resizing, including on Wayland.
pub fn frame(ui: &Ui, r: Rect) {
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    panel(
        ui.painter(),
        r,
        if maximized { 0 } else { 15 },
        BG,
        if maximized { BG } else { c(0x413b53) },
    );
    if maximized {
        return;
    }
    let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    if r.shrink(6.).contains(pointer) {
        return;
    }
    let left = pointer.x < r.left() + 15.;
    let right = pointer.x > r.right() - 15.;
    let top = pointer.y < r.top() + 15.;
    let bottom = pointer.y > r.bottom() - 15.;
    use ResizeDirection::*;
    let (direction, cursor) = match (left, right, top, bottom) {
        (true, _, true, _) => (NorthWest, CursorIcon::ResizeNwSe),
        (true, _, _, true) => (SouthWest, CursorIcon::ResizeNeSw),
        (_, true, true, _) => (NorthEast, CursorIcon::ResizeNeSw),
        (_, true, _, true) => (SouthEast, CursorIcon::ResizeNwSe),
        (true, _, _, _) => (West, CursorIcon::ResizeHorizontal),
        (_, true, _, _) => (East, CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (North, CursorIcon::ResizeVertical),
        _ => (South, CursorIcon::ResizeVertical),
    };
    ui.ctx().set_cursor_icon(cursor);
    if ui.input(|i| i.pointer.primary_pressed()) {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

pub fn titlebar(ui: &Ui, r: Rect, controls_start: f32, language: Language) {
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    let drag_area = Rect::from_min_max(pos2(7., 7.), pos2(controls_start - 6., r.bottom()));
    let drag = ui.interact(
        drag_area,
        ui.id().with("title-drag"),
        Sense::click_and_drag(),
    );
    if drag.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if drag.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let p = ui.painter();
    let y = r.center().y;
    let end = r.right() + 9.;
    p.vline(end - 121., y - 13.0..=y + 13., Stroke::new(1_f32, EDGE));
    let maximize = if maximized {
        language.t("Restore", "Wiederherstellen")
    } else {
        language.t("Maximize", "Maximieren")
    };
    for (n, (symbol, hint, cmd)) in [
        (
            icon::MINUS,
            language.t("Minimize", "Minimieren"),
            ViewportCommand::Minimized(true),
        ),
        (
            if maximized {
                icon::COPY_SIMPLE
            } else {
                icon::SQUARE
            },
            maximize,
            ViewportCommand::Maximized(!maximized),
        ),
        (
            icon::X,
            language.t("Close", "Schließen"),
            ViewportCommand::Close,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let at = pos2(end - 86. + n as f32 * 36., y);
        let hit = ui.interact(
            Rect::from_center_size(at, vec2(34., 36.)),
            ui.id().with(("window", n)),
            Sense::click(),
        );
        let hover = hit.hovered();
        let fill = match (n, hover) {
            (2, true) => c(0xc84968),
            (_, true) => c(0x3e3259),
            (2, false) => c(0x302a3e),
            _ => Color32::TRANSPARENT,
        };
        p.circle_filled(at, 14., fill);
        glyph(
            p,
            at,
            symbol,
            if n == 1 { 15. } else { 17. },
            if hover { Color32::WHITE } else { SUB },
        );
        if hit
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(hint)
            .clicked()
        {
            ui.ctx().send_viewport_cmd(cmd);
        }
    }
}
