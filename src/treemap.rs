use crate::{
    App, Dialog,
    art::*,
    view::{check, clipped, hit},
};
use eframe::egui::{self, *};
use egui_phosphor::regular as icon;
use std::cmp::Reverse;

// Input weights are in descending order. Fill the short side of the
// remaining space until adding another item would make the worst aspect
// ratio in that row worse. Do all area arithmetic before applying gutters.
fn squarify(mut bounds: Rect, weights: &[u64]) -> Vec<Rect> {
    let mut remaining = weights.iter().map(|&n| n as f64).sum::<f64>();
    // When every folder occupies zero blocks, give them equal space.
    let equal = remaining == 0.;
    let weight = |i: usize| if equal { 1. } else { weights[i] as f64 };
    if equal {
        remaining = weights.len() as f64;
    }
    let mut tiles = Vec::with_capacity(weights.len());
    while tiles.len() < weights.len() {
        let start = tiles.len();
        if weight(start) == 0. || remaining <= 0. || !bounds.is_positive() {
            tiles.resize(weights.len(), Rect::from_min_size(bounds.max, Vec2::ZERO));
            break;
        }
        let column = bounds.width() > bounds.height();
        let short = bounds.width().min(bounds.height()) as f64;
        let scale = bounds.area() as f64 / remaining;
        let mut worst = f64::INFINITY;
        let mut sum = 0.;
        let mut end = start;
        while end < weights.len() && weight(end) > 0. {
            let next = sum + weight(end);
            let strip = (next / short).powi(2) * scale;
            let ratio = (weight(start) / strip).max(strip / weight(end));
            if ratio > worst {
                break;
            }
            worst = ratio;
            sum = next;
            end += 1;
        }
        let fraction = (sum / remaining).min(1.) as f32;
        let mut row = bounds;
        if column {
            row.max.x = bounds.left() + bounds.width() * fraction;
            bounds.min.x = row.right();
        } else {
            row.max.y = bounds.top() + bounds.height() * fraction;
            bounds.min.y = row.bottom();
        }
        let mut used = 0.;
        let mut tile = row;
        for i in start..end {
            used += weight(i);
            let t = (used / sum).min(1.) as f32;
            if column {
                tile.max.y = row.top() + row.height() * t;
                tiles.push(tile);
                tile.min.y = tile.max.y;
            } else {
                tile.max.x = row.left() + row.width() * t;
                tiles.push(tile);
                tile.min.x = tile.max.x;
            }
        }
        remaining -= sum;
    }
    tiles
}

fn small(rect: Rect) -> bool {
    rect.width() < 103. || rect.height() < 65.
}

impl App {
    pub(super) fn treemap(&mut self, ui: &mut egui::Ui, r: Rect, ids: &[usize]) {
        let l = self.language;
        let p = ui.painter();
        panel(p, r, 14, PANEL, EDGE);

        // Zoom is local to this view. A filter change, rescan, trash operation
        // or a gap spent in the table always restores the overview.
        let focus_id = ui.id().with("map-focus");
        let mut ordered = ids.to_vec();
        ordered.sort_unstable_by_key(|&id| (Reverse(self.report.entries[id].bytes()), id));
        let frame = ui.ctx().cumulative_frame_nr();
        let mut offset = ui
            .data_mut(|d| d.remove_temp::<(u64, usize, usize)>(focus_id))
            .filter(|&(last, len, start)| {
                frame.saturating_sub(last) <= 1 && len == ordered.len() && start < len
            })
            .map_or(0, |(_, _, start)| start);
        if std::mem::take(&mut self.reset_scroll) {
            self.selected.clear();
            offset = 0;
        }
        let visible = &ordered[offset..];
        let weights: Vec<_> = visible
            .iter()
            .map(|&id| self.report.entries[id].bytes())
            .collect();
        let bounds = r.shrink(8.).with_min_y(r.top() + 41.);
        let mut tiles = squarify(bounds, &weights);
        for rect in &mut tiles {
            let gutter = (rect.width().min(rect.height()) * 0.06).min(2.);
            *rect = rect.shrink(gutter);
        }
        let y = r.top() + 22.;
        let mut x = r.left() + 17.;
        if offset > 0 {
            let back = box_at(x - 7., y - 14., 115., 28.);
            let action = hit(ui, back, "map-back");
            if action.hovered() {
                p.rect_filled(back, 7, c(0x302442));
            }
            glyph(p, pos2(x + 8., y), icon::ARROW_LEFT, 17., ACCENT);
            txt(
                p,
                pos2(x + 26., y),
                l.t("Overview", "Übersicht"),
                13.,
                true,
                ACCENT,
            );
            if !action.clicked() {
                ui.data_mut(|d| d.insert_temp(focus_id, (frame, ordered.len(), offset)));
            }
            x += 118.;
        }
        let total = l.size(weights.iter().copied().fold(0, u64::saturating_add));
        let title = txt(
            p,
            pos2(x, y),
            &format!("{} {}", total, l.t("on disk", "belegt")),
            14.,
            true,
            FG,
        );
        let unit = if visible.len() == 1 {
            l.t("item", "Eintrag")
        } else {
            l.t("items", "Einträge")
        };
        let count = txt(
            p,
            pos2(title.right() + 10., y),
            &format!("·   {} {unit}", visible.len()),
            13.,
            false,
            SUB,
        );
        let hint = l.t(
            "Click for details. Tick a box to select.",
            "Klick für Details, Häkchen zur Auswahl.",
        );
        clipped(
            p,
            pos2(count.right() + 22., y),
            hint,
            (r.right() - count.right() - 280.).max(40.),
            font(13., false),
            DIM,
        );

        // The narrowest tiles can be smaller than one pixel, or zero. Keep
        // an exact map, plus a separate pointer target for the entire tail.
        if let Some(first) = tiles.iter().position(|&rect| small(rect)) {
            let tail = &visible[first..];
            let menu = box_at(r.right() - 182., y - 14., 170., 28.);
            let response = hit(ui, menu, "map-tail");
            p.rect_filled(
                menu,
                7,
                if response.hovered() {
                    c(0x473261)
                } else {
                    c(0x302442)
                },
            );
            center(
                p,
                menu.center() - vec2(8., 0.),
                &format!("{} ({})", l.t("Small items", "Kleine Einträge"), tail.len()),
                13.,
                true,
                ACCENT,
            );
            glyph(
                p,
                menu.right_center() - vec2(15., 0.),
                icon::CARET_DOWN,
                14.,
                ACCENT,
            );
            Popup::menu(&response)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_width(324.);
                    if first > 0
                        && ui
                            .button(l.t("Zoom in on smaller items", "Kleine Einträge vergrößern"))
                            .clicked()
                    {
                        for id in &visible[..first] {
                            self.selected.remove(id);
                        }
                        ui.data_mut(|d| {
                            d.insert_temp(focus_id, (frame, ordered.len(), offset + first))
                        });
                        ui.close();
                    }
                    ScrollArea::vertical().max_height(220.).show_rows(
                        ui,
                        38.,
                        tail.len(),
                        |ui, range| {
                            for &id in &tail[range] {
                                let (_, row) = ui.allocate_space(vec2(ui.available_width(), 38.));
                                self.map_item(ui, row, id, true);
                            }
                        },
                    );
                });
        }
        for (&id, rect) in visible.iter().zip(tiles) {
            if rect.width().min(rect.height()) >= 1. {
                self.map_item(ui, rect, id, false);
            }
        }
    }

    fn map_item(&mut self, ui: &Ui, r: Rect, id: usize, in_menu: bool) {
        let l = self.language;
        let e = &self.report.entries[id];
        let color = e.kind.color();
        let checked = self.selected.contains(&id);
        let blocked = !self.can_select(id);
        let res = hit(ui, r, ("map-tile", in_menu, id));
        let p = ui.painter().with_clip_rect(r);
        let fill = if checked {
            0.4
        } else if res.hovered() {
            0.34
        } else {
            0.22
        };
        let edge = if checked {
            FG
        } else if res.hovered() {
            color
        } else {
            mix(PANEL, color, 0.44)
        };
        let radius = (r.height().min(r.width()) * 0.14).min(10.) as u8;
        p.rect(
            r,
            radius,
            mix(PANEL, color, fill),
            Stroke::new(if checked { 2_f32 } else { 1_f32 }, edge),
            StrokeKind::Inside,
        );

        let regular = in_menu || !small(r);
        let large = !in_menu && r.width() >= 150. && r.height() >= 108.;
        let pad = if large { 15. } else { 9. };
        let x = r.left() + pad;
        let at = pos2(
            r.right() - pad - 8.,
            if in_menu {
                r.center().y
            } else {
                r.top() + pad + 8.
            },
        );
        if regular {
            if blocked {
                glyph(&p, at, icon::LOCK_KEY, 19., AMBER);
            } else {
                p.rect_filled(
                    Rect::from_center_size(at, vec2(17., 17.)),
                    5,
                    mix(BG, color, 0.1),
                );
                check(&p, at, checked, false);
            }
        }
        let size = l.size(e.bytes());
        if in_menu {
            clipped(
                &p,
                pos2(x, r.center().y),
                &e.title,
                r.width() - 125.,
                font(13., true),
                FG,
            );
            p.text(
                at - vec2(24., 0.),
                Align2::RIGHT_CENTER,
                size,
                font(13., true),
                FG,
            );
        } else if large {
            let tall = r.height() >= 145. && r.width() >= 196.;
            let head = at.y + if tall { 8. } else { 0. };
            let mut start = x;
            if tall {
                e.kind.symbol(&p, pos2(x + 17., head));
                start += 44.;
            }
            clipped(
                &p,
                pos2(start, head),
                l.category(e.kind),
                at.x - start - 18.,
                font(12.5, true),
                mix(color, FG, 0.35),
            );
            let base = r.bottom() - pad - 9.;
            clipped(
                &p,
                pos2(x, base - 25.),
                &e.title,
                r.width() - 2. * pad,
                font(if tall { 19. } else { 15. }, true),
                FG,
            );
            let label = txt(&p, pos2(x, base), &size, 14., true, FG);
            let risk = e.risk();
            let status = if blocked {
                l.t("Locked", "Gesperrt")
            } else {
                risk.label(l)
            };
            if r.right() - label.right() > 101. {
                let tag = p.text(
                    pos2(r.right() - pad, base),
                    Align2::RIGHT_CENTER,
                    status,
                    font(12., false),
                    FG,
                );
                p.circle_filled(
                    pos2(tag.left() - 9., base),
                    3.7,
                    if blocked { AMBER } else { risk.color() },
                );
            }
        } else if regular {
            clipped(
                &p,
                pos2(x, at.y),
                &e.title,
                at.x - x - 16.,
                font(13., true),
                FG,
            );
            clipped(
                &p,
                pos2(x, r.bottom() - 17.),
                &size,
                r.width() - 2. * pad,
                font(12., false),
                FG,
            );
        } else if r.width() >= 48. && r.height() >= 21. {
            clipped(
                &p,
                pos2(r.left() + 6., r.center().y),
                &e.title,
                r.width() - 12.,
                font(11., true),
                FG,
            );
        }
        if res.clicked() {
            let toggle = regular
                && !blocked
                && res
                    .interact_pointer_pos()
                    .is_some_and(|pos| pos.distance(at) <= 16.);
            if toggle {
                if !self.selected.remove(&id) {
                    self.selected.insert(id);
                }
            } else {
                self.dialog = Some(Dialog::Detail(id));
                if in_menu {
                    ui.close();
                }
            }
        }
        res.on_hover_ui(|ui| {
            ui.set_max_width(360.);
            ui.strong(&e.title);
            ui.label(self.path_label(&e.path));
            ui.label(format!(
                "{}  ·  {}  ·  {}",
                l.category(e.kind),
                l.size(e.bytes()),
                l.age(e.days())
            ));
            ui.label(format!(
                "{} {}  ·  {}",
                l.t("Risk", "Risiko"),
                e.risk().label(l),
                e.git.label(l)
            ));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_bounds_are_preserved() {
        for size in [vec2(965., 307.), vec2(242., 630.), vec2(365., 365.)] {
            let bounds = Rect::from_min_size(pos2(35., 365.), size);
            let weights = [96, 44, 32, 28, 5, 4, 3, 2, 2, 1];
            let tiles = squarify(bounds, &weights);
            assert_eq!(tiles.len(), weights.len());
            let total = weights.iter().sum::<u64>() as f32;
            for (i, tile) in tiles.iter().enumerate() {
                assert!(bounds.expand(0.001).contains_rect(*tile));
                assert!(tile.is_positive());
                assert!((tile.area() / bounds.area() - weights[i] as f32 / total).abs() < 0.00001);
                for prev in &tiles[..i] {
                    assert!(!prev.intersect(*tile).is_positive());
                }
            }
        }
    }

    #[test]
    fn small_and_empty_folders_stay_reachable() {
        let bounds = box_at(0., 0., 970., 300.);
        assert!(squarify(bounds, &[]).is_empty());
        let sizes = [u64::MAX, 123, 1, 0];
        let tiles = squarify(bounds, &sizes);
        assert_eq!(tiles.len(), sizes.len());
        assert_eq!(tiles.iter().position(|&rect| small(rect)), Some(1));
        assert!(tiles.iter().all(Rect::is_finite));
        let empty = squarify(bounds, &[0, 0, 0]);
        assert!(
            empty
                .iter()
                .all(|rect| rect.area() > 0. && rect.is_finite())
        );
        let dense = squarify(bounds, &[1; 2048]);
        assert_eq!(dense.len(), 2048);
        assert!(dense.iter().all(|&rect| small(rect)));
    }
}
