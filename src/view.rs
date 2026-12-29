use crate::{
    App, Dialog, Filters, Language, Pick, Risk, Sort, Task,
    art::*,
    scan::{Entry, Kind},
};
use chrono::{DateTime, Local};
use eframe::egui::*;
use egui_phosphor::regular as icon;
use std::{collections::HashSet, process::Command, sync::atomic::Ordering::Relaxed, thread};

pub(super) fn clipped(p: &Painter, pos: Pos2, s: &str, width: f32, style: FontId, color: Color32) {
    let mut job = text::LayoutJob::simple_singleline(s.replace(['\n', '\r'], " "), style, color);
    job.wrap = text::TextWrapping::truncate_at_width(width);
    let g = p.layout_job(job);
    p.galley(pos - vec2(0., g.size().y * 0.5), g, color);
}

pub(super) fn hit(ui: &Ui, r: Rect, id: impl std::hash::Hash) -> Response {
    ui.interact(r, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Outline,
    Primary,
    Muted,
    Drop,
}

fn button(ui: &Ui, r: Rect, id: &str, symbol: &str, label: &str, style: Style) -> Response {
    let res = if style == Style::Muted {
        ui.interact(r, ui.id().with(id), Sense::hover())
    } else {
        hit(ui, r, id)
    };
    let p = ui.painter();
    let (fill, edge, fg) = match style {
        Style::Primary => (PURPLE, c(0xa679ff), Color32::WHITE),
        Style::Muted => (c(0x35284d), c(0x453260), c(0xa08cbe)),
        _ => (PANEL, c(0x353441), FG),
    };
    let hover = res.hovered() && style != Style::Muted;
    panel(
        p,
        r,
        9,
        if hover { mix(fill, ACCENT, 0.15) } else { fill },
        if hover { ACCENT } else { edge },
    );
    let cy = r.center().y;
    if label.is_empty() {
        glyph(p, r.center(), symbol, 21., SUB);
    } else if style == Style::Drop {
        glyph(p, pos2(r.left() + 20., cy), symbol, 18., SUB);
        clipped(
            p,
            pos2(r.left() + 37., cy),
            label,
            r.width() - 66.,
            font(13., false),
            FG,
        );
        glyph(p, pos2(r.right() - 17., cy), icon::CARET_DOWN, 14., DIM);
    } else {
        let w = p
            .layout_no_wrap(label.to_string(), font(14., true), fg)
            .size()
            .x;
        let x = r.center().x - w * 0.5 + 13.;
        glyph(p, pos2(x - 18., cy), symbol, 19., fg);
        txt(p, pos2(x, cy), label, 14., true, fg);
    }
    res
}

pub(super) fn check(p: &Painter, at: Pos2, checked: bool, partial: bool) {
    let on = checked || partial;
    panel(
        p,
        Rect::from_center_size(at, vec2(17., 17.)),
        5,
        if on { PURPLE } else { Color32::TRANSPARENT },
        if on { ACCENT } else { c(0x59596b) },
    );
    if on {
        glyph(
            p,
            at,
            if partial { icon::MINUS } else { icon::CHECK },
            15.,
            FG,
        );
    }
}

impl Risk {
    pub fn color(self) -> Color32 {
        match self {
            Self::Low => c(0x61dabb),
            Self::Medium => AMBER,
            Self::High => c(0xff889b),
        }
    }
}

impl App {
    pub fn ui(&mut self, ctx: &Context) {
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let r = ui.max_rect();
            crate::window::frame(ui, r);
            let x = f32::min(36., r.width() * 0.03);
            let width = r.width() - x * 2.;
            let top = box_at(x, 0., width, 80.);
            let bottom = box_at(x, r.bottom() - 72., width, 72.);
            let setup = !self.has_results || matches!(self.task, Some((Task::Scan(_), _)));
            self.header(ui, top, setup);
            if setup {
                self.scan_setup(ui, r.with_min_y(top.bottom()));
                return;
            }
            self.summary(ui, box_at(x, 97., width, 182.));
            let ids = self.filters_bar(ui, box_at(x, 295., width, 60.));
            let table = box_at(x, 365., width, bottom.top() - 365.);
            if self.task.is_some() {
                ui.disable();
            }
            if self.show_map && !ids.is_empty() {
                self.treemap(ui, table, &ids);
            } else {
                self.table(ui, table, &ids);
            }
            self.footer(ui, bottom);
        });
        self.modal(ctx);
    }

    fn header(&mut self, ui: &mut Ui, r: Rect, setup: bool) {
        let l = self.language;
        let p = ui.painter();
        let mid = r.center().y;
        let end = r.right() - 132.;
        let busy = matches!(self.task, Some((Task::Trash | Task::Pick, _)));
        let folder = box_at(end - 469., mid - 20., 257., 40.);
        crate::window::titlebar(ui, r, if setup { end - 40. } else { folder.left() }, l);
        p.image(
            self.logo.id(),
            Rect::from_center_size(pos2(r.left() + 20., mid), vec2(44., 44.)),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        let brand = txt(p, pos2(r.left() + 53., mid), "DevCache", 22., true, FG);
        txt(p, pos2(brand.max.x + 5., mid), "Manager", 22., true, ACCENT);
        p.hline(
            1.0..=ui.max_rect().right() - 1.,
            r.bottom(),
            Stroke::new(1_f32, EDGE),
        );
        if !setup {
            let response = button(
                ui,
                folder,
                "folder",
                icon::FOLDER,
                &self.folder_label(),
                Style::Drop,
            );
            if response
                .on_hover_text(l.t("Manage project folders", "Projektordner verwalten"))
                .clicked()
                && !busy
            {
                self.dialog = Some(Dialog::Folders);
            }
            if button(
                ui,
                box_at(end - 200., mid - 20., 148., 40.),
                "rescan",
                icon::ARROWS_CLOCKWISE,
                l.t("Rescan", "Neu scannen"),
                if busy { Style::Muted } else { Style::Primary },
            )
            .clicked()
            {
                self.start_scan();
            }
        }
        if button(
            ui,
            box_at(end - 40., mid - 20., 40., 40.),
            "settings",
            icon::GEAR_SIX,
            "",
            Style::Outline,
        )
        .on_hover_text(l.t("Settings", "Einstellungen"))
        .clicked()
            && !busy
        {
            self.dialog = Some(Dialog::Settings);
        }
    }

    fn scan_setup(&mut self, ui: &mut Ui, r: Rect) {
        let l = self.language;
        let p = &ui.painter().clone();
        let rows = self.roots.len().min(3) as f32;
        let h = (452. + 54. * (rows - 1.)).min(r.height() - 66.);
        let card = Rect::from_center_size(r.center() - vec2(0., 10.), vec2(668., h));
        let x = card.left() + 32.;
        let y = card.top();
        let w = card.width() - 64.;
        let picking = matches!(self.task, Some((Task::Pick, _)));
        let scanning = matches!(self.task, Some((Task::Scan(_), _)));
        let heading = if scanning {
            l.t("Scanning projects", "Projekte werden geprüft")
        } else {
            l.t("Scan your projects", "Projekte scannen")
        };
        let caption = if let Some((Task::Scan(progress), _)) = &self.task {
            format!(
                "{} {}",
                progress.dirs.load(Relaxed),
                l.t("folders checked", "Ordner geprüft")
            )
        } else {
            l.t(
                "Find large caches and build artifacts.",
                "Große Caches und Build-Artefakte finden.",
            )
            .to_owned()
        };
        panel(p, card, 18, PANEL, EDGE);
        hero(p, card.with_max_y(y + 165.));
        txt(p, pos2(x, y + 64.), heading, 28., true, FG);
        txt(p, pos2(x, y + 101.), &caption, 15., false, SUB);
        if scanning {
            let phase = ui.input(|i| (i.time * 2.7).sin() as f32);
            p.rect_filled(box_at(x, y + 126., 300., 4.), 2, c(0x41315e));
            p.rect_filled(
                box_at(x + 111. * (1. + phase), y + 126., 78., 4.),
                2,
                ACCENT,
            );
            ui.ctx().request_repaint();
        }
        txt(
            p,
            pos2(x, y + 199.),
            l.t("Project folders", "Projektordner"),
            14.,
            true,
            FG,
        );
        let add = box_at(x + w - 150., y + 182., 150., 34.);
        if button(
            ui,
            add,
            "add",
            icon::PLUS,
            l.t("Add folder", "Hinzufügen"),
            if picking {
                Style::Muted
            } else {
                Style::Outline
            },
        )
        .clicked()
        {
            self.pick(Pick::Add);
        }
        let area = box_at(x, y + 228., w, h - 398.);
        self.folder_list(ui, area, picking);
        let cache = box_at(x, card.bottom() - 142., w - 192., 36.);
        let shield = box_at(cache.right() + 4., cache.top(), 188., 36.);
        let protection = hit(ui, shield, "setup-protected");
        let text = format!(
            "{} ({})",
            l.t("Protected", "Geschützt"),
            self.protected.len()
        );
        let color = if protection.hovered() { FG } else { ACCENT };
        let label = p.text(
            pos2(shield.right() - 4., shield.center().y),
            Align2::RIGHT_CENTER,
            text,
            font(13.5, true),
            color,
        );
        glyph(
            p,
            pos2(label.left() - 15., shield.center().y),
            icon::SHIELD_CHECK,
            19.,
            color,
        );
        if protection
            .on_hover_text(l.t("Manage protected folders", "Geschützte Ordner verwalten"))
            .clicked()
            && !picking
        {
            self.dialog = Some(Dialog::Protected);
        }
        let toggle = hit(ui, cache, "setup-caches");
        check(p, pos2(x + 9., cache.center().y), self.caches, false);
        txt(
            p,
            pos2(x + 29., cache.center().y),
            l.t(
                "Include global package caches",
                "Globale Paket-Caches einbeziehen",
            ),
            14.,
            false,
            if toggle.hovered() { FG } else { SUB },
        );
        if toggle.clicked() && !picking {
            self.caches = !self.caches;
            self.reset_scope();
        }
        let action = box_at(x, card.bottom() - 82., w, 50.);
        if scanning {
            if button(
                ui,
                action,
                "cancel",
                icon::X,
                l.t("Cancel scan", "Scan abbrechen"),
                Style::Outline,
            )
            .clicked()
            {
                self.cancel_scan();
            }
        } else if button(
            ui,
            action,
            "start",
            icon::SCAN,
            l.t("Start scan", "Scan starten"),
            if picking {
                Style::Muted
            } else {
                Style::Primary
            },
        )
        .clicked()
        {
            self.start_scan();
        }
        if let Some(message) = self
            .config_error
            .as_ref()
            .or_else(|| self.errors.first())
            .or_else(|| (!self.notice.is_empty()).then_some(&self.notice))
        {
            let at = card.center_bottom() + vec2(0., 21.);
            let mut job =
                text::LayoutJob::simple_singleline(message.clone(), font(13., false), SUB);
            job.wrap = text::TextWrapping::truncate_at_width(card.width());
            let g = p.layout_job(job);
            p.galley(at - g.size() * 0.5, g, SUB);
            ui.interact(
                Rect::from_center_size(at, vec2(w, 24.)),
                ui.id().with("notice"),
                Sense::hover(),
            )
            .on_hover_text(message);
        }
    }

    fn folder_label(&self) -> String {
        if self.roots.len() == 1 {
            self.path_label(&self.roots[0])
        } else {
            format!(
                "{} {}",
                self.roots.len(),
                self.language.t("project folders", "Projektordner")
            )
        }
    }

    fn folder_list(&mut self, ui: &mut Ui, area: Rect, busy: bool) {
        let l = self.language;
        let mut rows = ui.new_child(
            UiBuilder::new()
                .max_rect(area)
                .layout(Layout::top_down(Align::Min)),
        );
        rows.spacing_mut().item_spacing.y = 0.;
        let mut remove = None;
        let mut replace = None;
        ScrollArea::vertical()
            .id_salt("scan-roots")
            .auto_shrink(false)
            .show_rows(&mut rows, 54., self.roots.len(), |ui, range| {
                for i in range {
                    let (_, row) = ui.allocate_space(vec2(ui.available_width(), 54.));
                    let field = row
                        .with_max_y(row.top() + 46.)
                        .with_max_x(row.right() - if self.roots.len() > 1 { 48. } else { 0. });
                    let change = hit(ui, field, ("choose-root", i));
                    let p = ui.painter();
                    panel(
                        p,
                        field,
                        10,
                        BG,
                        if change.hovered() {
                            ACCENT
                        } else {
                            c(0x403b4f)
                        },
                    );
                    glyph(
                        p,
                        pos2(field.left() + 23., field.center().y),
                        icon::FOLDER_OPEN,
                        21.,
                        ACCENT,
                    );
                    let path = self.path_label(&self.roots[i]);
                    let width = field.width() - 150.;
                    clipped(
                        p,
                        pos2(field.left() + 44., field.center().y),
                        &path,
                        width,
                        font(14., false),
                        FG,
                    );
                    if p.layout_no_wrap(path.clone(), font(14., false), FG)
                        .size()
                        .x
                        > width
                    {
                        change.clone().on_hover_text_at_pointer(path);
                    }
                    let browse = box_at(field.right() - 94., field.top() + 6., 88., 34.);
                    p.rect_filled(
                        browse,
                        7,
                        if change.hovered() {
                            c(0x483469)
                        } else {
                            c(0x302442)
                        },
                    );
                    center(
                        p,
                        browse.center(),
                        l.t("Change…", "Ändern…"),
                        13.,
                        true,
                        ACCENT,
                    );
                    if change.clicked() && !busy {
                        replace = Some(i);
                    }
                    if self.roots.len() > 1 {
                        let close = hit(
                            ui,
                            box_at(row.right() - 43., field.top() + 4., 38., 38.),
                            ("remove-root", i),
                        );
                        glyph(
                            p,
                            close.rect.center(),
                            icon::X,
                            17.,
                            if close.hovered() { FG } else { DIM },
                        );
                        if close
                            .on_hover_text(l.t("Remove from scan", "Aus Scan entfernen"))
                            .clicked()
                            && !busy
                        {
                            remove = Some(i);
                        }
                    }
                }
            });
        if let Some(i) = remove {
            self.remove_root(i);
        }
        if let Some(i) = replace {
            self.pick(Pick::Replace(i));
        }
    }

    fn summary(&mut self, ui: &Ui, r: Rect) {
        let l = self.language;
        let p = ui.painter();
        let left = r.with_max_x(r.left() + r.width() * 0.51 - 9.);
        let right = r.with_min_x(left.right() + 18.);
        let mut totals = [0_u64; 5];
        let mut projects = HashSet::new();
        let mut inactive = HashSet::new();
        for e in &self.report.entries {
            totals[e.kind as usize] += e.bytes();
            if e.kind != Kind::Package {
                projects.insert(&e.project);
                if e.days() >= 90 {
                    inactive.insert(&e.project);
                }
            }
        }
        hero(p, left);
        let x = left.left() + 26.;
        let y = left.top() + 35.;
        glyph(p, pos2(x + 10., y), icon::HARD_DRIVES, 21., ACCENT);
        let caption = txt(
            p,
            pos2(x + 31., y),
            l.t("Reclaimable space", "Freigebbarer Speicher"),
            15.,
            true,
            c(0xe4dbfa),
        );
        let info = pos2(caption.right() + 17., y);
        glyph(p, info, icon::INFO, 17., c(0xb9a7d6));
        if hit(ui, Rect::from_center_size(info, vec2(23., 23.)), "help")
            .on_hover_text(l.t(
                "How is storage calculated?",
                "Wie wird der Speicher berechnet?",
            ))
            .clicked()
        {
            self.dialog = Some(Dialog::Help);
        }
        let amount = l.size(
            self.report
                .entries
                .iter()
                .enumerate()
                .filter(|(i, _)| self.can_select(*i))
                .map(|(_, e)| e.bytes())
                .sum(),
        );
        let (num, unit) = amount.split_once(' ').unwrap();
        let digits = txt(p, pos2(x - 2., left.center().y - 3.), num, 51., true, FG);
        txt(
            p,
            pos2(digits.right() + 8., left.center().y + 4.),
            unit,
            32.,
            true,
            ACCENT,
        );
        let by = left.bottom() - 35.;
        glyph(p, pos2(x + 9., by), icon::FOLDERS, 19., ACCENT);
        let n = projects.len();
        let projects = txt(
            p,
            pos2(x + 26., by),
            &format!(
                "{n} {}",
                if n == 1 {
                    l.t("project", "Projekt")
                } else {
                    l.t("projects", "Projekte")
                }
            ),
            13.5,
            false,
            c(0xd2c7ea),
        );
        let x = projects.right() + 17.;
        p.vline(x, by - 7.0..=by + 7., Stroke::new(1_f32, c(0x594675)));
        glyph(
            p,
            pos2(x + 23., by),
            icon::CLOCK_COUNTER_CLOCKWISE,
            18.,
            ACCENT,
        );
        let inactive = txt(
            p,
            pos2(x + 39., by),
            &format!("{} {}", inactive.len(), l.t("inactive", "inaktiv")),
            13.5,
            false,
            c(0xd2c7ea),
        );
        if hit(ui, inactive.expand(4.), "inactive")
            .on_hover_text(l.t(
                "Show items unchanged for at least 90 days",
                "Funde mit mindestens 90 Tagen ohne Änderung anzeigen",
            ))
            .clicked()
        {
            self.filters = Filters {
                age: 90,
                ..Default::default()
            };
            self.reset_scroll = true;
        }
        panel(p, right, 17, PANEL, EDGE);
        let dx = (right.width() * 0.2).clamp(89., 116.);
        donut(
            p,
            pos2(right.left() + dx, right.center().y),
            &totals,
            self.report.entries.len(),
            if self.report.entries.len() == 1 {
                l.t("item", "Fund")
            } else {
                l.t("items", "Funde")
            },
        );
        let x = right.left() + dx + 91.;
        for k in Kind::ALL {
            let y = right.center().y + (k as i32 - 2) as f32 * 29.;
            let area = box_at(x - 12., y - 13., right.right() - x - 8., 26.);
            let response = hit(ui, area, ("legend", k as usize));
            if response.hovered() || self.filters.category == Some(k) {
                p.rect_filled(area, 6, c(0x282634));
            }
            p.circle_filled(pos2(x, y), 4.4, k.color());
            txt(p, pos2(x + 15., y), l.category(k), 13.5, false, SUB);
            p.text(
                pos2(right.right() - 27., y),
                Align2::RIGHT_CENTER,
                l.size(totals[k as usize]),
                font(13.5, true),
                FG,
            );
            if response.clicked() {
                self.filters.category = if self.filters.category == Some(k) {
                    None
                } else {
                    Some(k)
                };
                self.reset_scroll = true;
            }
        }
    }

    fn filters_bar(&mut self, ui: &mut Ui, r: Rect) -> Vec<usize> {
        let l = self.language;
        let y = r.center().y;
        let title = txt(
            ui.painter(),
            pos2(r.left(), y),
            l.t("Results", "Ergebnisse"),
            21.,
            true,
            FG,
        );
        let wide = r.width() >= 1030.;
        let item_w = if wide { 85. } else { 37. };
        let switch = box_at(title.right() + 76., y - 18., 2. * item_w + 6., 36.);
        panel(ui.painter(), switch, 9, PANEL, c(0x353441));
        for (is_map, icon, text, tip) in [
            (
                false,
                icon::LIST,
                l.t("List", "Liste"),
                l.t("List view", "Listenansicht"),
            ),
            (
                true,
                icon::LAYOUT,
                l.t("Map", "Karte"),
                l.t("Interactive storage map", "Interaktive Speicherkarte"),
            ),
        ] {
            let item = box_at(
                switch.left() + 3. + if is_map { item_w } else { 0. },
                y - 15.,
                item_w,
                30.,
            );
            let res = hit(ui, item, ("view", is_map));
            let fg = if self.show_map == is_map { ACCENT } else { SUB };
            if self.show_map == is_map || res.hovered() {
                ui.painter().rect_filled(
                    item,
                    7,
                    if self.show_map == is_map {
                        c(0x382852)
                    } else {
                        EDGE
                    },
                );
            }
            if wide {
                glyph(ui.painter(), pos2(item.left() + 19., y), icon, 17., fg);
                txt(
                    ui.painter(),
                    pos2(item.left() + 34., y),
                    text,
                    13.,
                    true,
                    fg,
                );
            } else {
                glyph(ui.painter(), item.center(), icon, 18., fg);
            }
            if res.on_hover_text(tip).clicked() {
                self.show_map = is_map;
            }
        }

        let risk_box = box_at(r.right() - 137., y - 18., 137., 36.);
        let age_box = box_at(risk_box.left() - 156., y - 18., 146., 36.);
        let kind_box = box_at(age_box.left() - 184., y - 18., 174., 36.);
        let search_w = (kind_box.left() - switch.right() - 28.).min(220.);
        let search = box_at(kind_box.left() - 10. - search_w, y - 18., search_w, 36.);
        panel(ui.painter(), search, 9, PANEL, c(0x353441));
        glyph(
            ui.painter(),
            pos2(search.left() + 19., y),
            icon::MAGNIFYING_GLASS,
            18.,
            DIM,
        );
        let mut field = search.shrink2(vec2(34., 4.));
        if self.filters.search.is_empty() {
            field.max.x = search.right() - 8.;
        }
        let edit = ui.place(
            field,
            TextEdit::singleline(&mut self.filters.search)
                .hint_text(if search_w < 185. {
                    l.t("Search…", "Suche…")
                } else {
                    l.t("Search projects …", "Projekt suchen …")
                })
                .font(font(13., false))
                .frame(false)
                .vertical_align(Align::Center),
        );
        if edit.changed() {
            self.reset_scroll = true;
        }
        if !self.filters.search.is_empty() {
            let at = pos2(search.right() - 18., y);
            glyph(ui.painter(), at, icon::X, 16., DIM);
            if hit(ui, Rect::from_center_size(at, vec2(26., 26.)), "clear").clicked() {
                self.filters.search.clear();
                self.reset_scroll = true;
            }
        }
        let res = button(
            ui,
            kind_box,
            "kind",
            icon::FUNNEL,
            self.filters
                .category
                .map_or(l.t("All categories", "Alle Kategorien"), |kind| {
                    l.category(kind)
                }),
            Style::Drop,
        );
        Popup::menu(&res).show(|ui| {
            ui.set_min_width(kind_box.width() - 12.);
            for k in std::iter::once(None).chain(Kind::ALL.map(Some)) {
                if ui
                    .selectable_label(
                        k == self.filters.category,
                        k.map_or(l.t("All categories", "Alle Kategorien"), |kind| {
                            l.category(kind)
                        }),
                    )
                    .clicked()
                {
                    self.filters.category = k;
                    self.reset_scroll = true;
                    ui.close();
                }
            }
        });
        let res = button(
            ui,
            age_box,
            "age",
            icon::CLOCK,
            &l.age_label(self.filters.age),
            Style::Drop,
        );
        Popup::menu(&res).show(|ui| {
            ui.set_min_width(age_box.width() - 12.);
            for age in [0, 30, 90, 180, 365] {
                if ui
                    .selectable_label(age == self.filters.age, l.age_label(age))
                    .clicked()
                {
                    self.filters.age = age;
                    self.reset_scroll = true;
                    ui.close();
                }
            }
        });
        let risk_label =
            |risk: Option<Risk>| risk.map_or(l.t("All risks", "Alle Risiken"), |v| v.label(l));
        let res = button(
            ui,
            risk_box,
            "risk",
            icon::SHIELD_CHECK,
            risk_label(self.filters.risk),
            Style::Drop,
        );
        Popup::menu(&res).show(|ui| {
            ui.set_min_width(risk_box.width() - 12.);
            for risk in [None, Some(Risk::Low), Some(Risk::Medium), Some(Risk::High)] {
                let text = RichText::new(risk_label(risk)).color(risk.map_or(FG, Risk::color));
                if ui
                    .selectable_label(risk == self.filters.risk, text)
                    .clicked()
                {
                    self.filters.risk = risk;
                    self.reset_scroll = true;
                    ui.close();
                }
            }
        });
        let ids = self.visible();
        let count = ids.len();
        let badge = Rect::from_center_size(
            pos2(title.right() + 28., y),
            vec2(if count > 999 { 56. } else { 38. }, 24.),
        );
        ui.painter().rect_filled(badge, 9, c(0x302146));
        center(
            ui.painter(),
            badge.center(),
            &count.to_string(),
            13.,
            true,
            ACCENT,
        );

        ids
    }
    fn table(&mut self, ui: &mut Ui, r: Rect, ids: &[usize]) {
        let l = self.language;
        if self.reset_scroll {
            self.selected.clear();
        }
        let p = ui.painter();
        panel(p, r, 14, PANEL, EDGE);
        let head = r.with_max_y(r.top() + 43.);
        let y = head.center().y;
        let x = r.left();
        let kind = x + r.width() * 0.39;
        let active = x + r.width() * 0.565;
        let risk = x + r.width() * 0.735;
        let amount = r.right() - 76.;
        let selectable = ids.iter().copied().filter(|&i| self.can_select(i));
        let all = !self.selected.is_empty() && self.selected.len() == selectable.clone().count();
        check(p, pos2(x + 26., y), all, !all && !self.selected.is_empty());
        if hit(ui, box_at(x + 7., y - 17., 38., 34.), "select-all")
            .on_hover_text(l.t(
                "Select all unlocked items in view",
                "Alle sichtbaren, entsperrten Einträge auswählen",
            ))
            .clicked()
        {
            self.selected = if all {
                HashSet::new()
            } else {
                selectable.collect()
            };
        }
        for (sort, label, col) in [
            (
                Sort::Project,
                l.t("Project / Path", "Projekt / Pfad"),
                x + 56.,
            ),
            (Sort::Category, l.t("Category", "Kategorie"), kind),
            (
                Sort::Activity,
                l.t("Last activity", "Letzte Aktivität"),
                active,
            ),
            (Sort::Risk, l.t("Risk", "Risiko"), risk),
            (Sort::Size, l.t("Size", "Größe"), amount - 46.),
        ] {
            let selected = self.sort == sort;
            let response = hit(
                ui,
                box_at(
                    col - 5.,
                    y - 17.,
                    if matches!(sort, Sort::Size | Sort::Risk) {
                        79.
                    } else {
                        136.
                    },
                    34.,
                ),
                label,
            );
            let fg = if selected {
                ACCENT
            } else if response.hovered() {
                FG
            } else {
                SUB
            };
            let t = txt(p, pos2(col, y), label, 13., true, fg);
            if selected || response.hovered() {
                glyph(
                    p,
                    pos2(t.right() + 13., y),
                    if self.desc && selected {
                        icon::ARROW_DOWN
                    } else {
                        icon::ARROW_UP
                    },
                    15.,
                    fg,
                );
            }
            if response.clicked() {
                self.desc = if selected {
                    !self.desc
                } else {
                    sort == Sort::Size
                };
                self.sort = sort;
            }
        }
        p.hline(
            x + 1.0..=r.right() - 1.,
            head.bottom(),
            Stroke::new(1_f32, EDGE),
        );
        let body = r.shrink(1.).with_min_y(head.bottom() + 1.);
        if ids.is_empty() {
            let loading = self.task.is_some();
            let filtered = !self.report.entries.is_empty();
            let msg = if loading {
                l.t("Scanning …", "Analyse läuft …")
            } else if filtered {
                l.t("No matching results", "Keine passenden Ergebnisse")
            } else if self.report.skipped > 0 {
                l.t(
                    "No items in the folders we could read",
                    "Keine Funde in den lesbaren Ordnern",
                )
            } else {
                l.t(
                    "No caches or build artifacts found",
                    "Keine Caches oder Build-Artefakte gefunden",
                )
            };
            center(p, body.center() - vec2(0., 18.), msg, 16., true, SUB);
            if !loading {
                let b = button(
                    ui,
                    Rect::from_center_size(body.center() + vec2(0., 26.), vec2(204., 36.)),
                    "empty",
                    if filtered { icon::X } else { icon::FOLDER_OPEN },
                    if filtered {
                        l.t("Reset filters", "Filter zurücksetzen")
                    } else {
                        l.t("Choose folder", "Ordner auswählen")
                    },
                    Style::Outline,
                );
                if b.clicked() {
                    if filtered {
                        self.filters = Filters::default();
                    } else {
                        self.dialog = Some(Dialog::Folders);
                    }
                }
            }
            return;
        }

        let mut rows = ui.new_child(
            UiBuilder::new()
                .max_rect(body)
                .layout(Layout::top_down(Align::Min)),
        );
        rows.spacing_mut().item_spacing.y = 0.;
        let mut scroll = ScrollArea::vertical().id_salt("entries").auto_shrink(false);
        if std::mem::take(&mut self.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let row_height = body.height() / (body.height() / 67.).round().max(1.);
        scroll.show_rows(&mut rows, row_height, ids.len(), |ui, range| {
            for n in range {
                let i = ids[n];
                let e = &self.report.entries[i];
                let (_, row) = ui.allocate_space(vec2(ui.available_width(), row_height));
                let y = row.center().y;
                let res = hit(ui, row.with_max_x(r.right() - 55.), ("row", i));
                let p = ui.painter();
                let checked = self.selected.contains(&i);
                let path = self.path_label(&e.path);
                if checked || res.hovered() {
                    p.rect_filled(
                        row.shrink2(vec2(2., 1.)),
                        7,
                        if checked { c(0x2a203e) } else { c(0x20202b) },
                    );
                }
                let locked = !self.can_select(i);
                if locked {
                    glyph(p, pos2(x + 26., y), icon::LOCK_SIMPLE, 19., AMBER);
                } else {
                    check(p, pos2(x + 26., y), checked, false);
                }
                let severity = e.risk();
                let color = severity.color();
                if e.git.blocked() {
                    glyph(p, pos2(risk + 6., y), icon::GIT_BRANCH, 17., color);
                } else {
                    p.circle_filled(pos2(risk + 5., y), 4., color);
                }
                txt(p, pos2(risk + 19., y), severity.label(l), 13., true, color);
                if res.hovered()
                    && (locked
                        || ui.input(|input| {
                            input
                                .pointer
                                .hover_pos()
                                .is_some_and(|pt| (risk - 6.0..risk + 100.).contains(&pt.x))
                        }))
                {
                    res.clone().on_hover_text_at_pointer(e.risk_reason(l));
                }
                e.kind.symbol(p, pos2(x + 74., y));
                let w = kind - x - 127.;
                clipped(
                    p,
                    pos2(x + 105., y - 10.),
                    &e.title,
                    w,
                    font(14.5, true),
                    FG,
                );
                clipped(p, pos2(x + 105., y + 11.), &path, w, font(12.5, false), DIM);
                let color = e.kind.color();
                let label = l.category(e.kind);
                let w = p
                    .layout_no_wrap(label.to_string(), font(12.5, true), color)
                    .size()
                    .x
                    + 21.;
                let badge = box_at(kind, y - 12.5, w, 25.);
                p.rect_filled(badge, 7, mix(PANEL, color, 0.12));
                center(p, badge.center(), label, 12.5, true, mix(color, FG, 0.14));
                let old = e.days() >= 90 && e.kind != Kind::Package;
                txt(
                    p,
                    pos2(active, y),
                    &l.age(e.days()),
                    13.5,
                    false,
                    if old { AMBER } else { SUB },
                );
                p.text(
                    pos2(amount + 17., y),
                    Align2::RIGHT_CENTER,
                    l.size(e.bytes()),
                    font(14., true),
                    FG,
                );
                let details = hit(
                    ui,
                    box_at(r.right() - 52., y - 20., 38., 40.),
                    ("details", i),
                );
                glyph(
                    p,
                    details.rect.center(),
                    icon::DOTS_THREE,
                    22.,
                    if details.hovered() { FG } else { DIM },
                );
                if details
                    .on_hover_text(l.t("Details and folder", "Details und Ordner"))
                    .clicked()
                {
                    self.dialog = Some(Dialog::Detail(i));
                }
                if res.clicked() {
                    if locked {
                        self.dialog = Some(Dialog::Detail(i));
                    } else if !self.selected.remove(&i) {
                        self.selected.insert(i);
                    }
                }
                if n + 1 < ids.len() {
                    p.hline(
                        x + 17.0..=r.right() - 17.,
                        row.bottom(),
                        Stroke::new(1_f32, EDGE),
                    );
                }
            }
        });
    }

    fn footer(&mut self, ui: &Ui, r: Rect) {
        let l = self.language;
        let p = ui.painter();
        let y = r.center().y;
        let x = r.left();
        if let Some((task, _)) = &self.task {
            let message = match task {
                Task::Scan(progress) => {
                    format!(
                        "{}  {} {}",
                        l.t("Scanning …", "Scanne …"),
                        progress.dirs.load(Relaxed),
                        l.t("folders checked", "Ordner geprüft")
                    )
                }
                Task::Pick => l.t("Choose a folder …", "Ordner auswählen …").into(),
                Task::Trash => l
                    .t(
                        "Checking and moving selected folders …",
                        "Auswahl wird geprüft und verschoben …",
                    )
                    .into(),
            };
            glyph(p, pos2(x + 10., y), icon::SCAN, 21., ACCENT);
            txt(p, pos2(x + 32., y), &message, 14., false, SUB);
        } else {
            let total = l.size(self.selected_entries().map(Entry::bytes).sum());
            let left = txt(
                p,
                pos2(x, y),
                &format!("{} {}", self.selected.len(), l.t("selected", "ausgewählt")),
                14.,
                false,
                SUB,
            );
            p.circle_filled(pos2(left.right() + 14., y), 2., DIM);
            let val = txt(p, pos2(left.right() + 28., y), &total, 14., true, ACCENT);
            let problems = self.report.skipped + self.errors.len();
            if problems > 0 {
                let area = box_at(val.right() + 22., y - 16., 170., 32.);
                glyph(p, pos2(area.left() + 10., y), icon::WARNING, 18., AMBER);
                txt(
                    p,
                    pos2(area.left() + 26., y),
                    &format!(
                        "{problems} {}",
                        if problems == 1 {
                            l.t("notice", "Hinweis")
                        } else {
                            l.t("notices", "Hinweise")
                        }
                    ),
                    13.,
                    false,
                    AMBER,
                );
                if hit(ui, area, "errors").clicked() {
                    self.dialog = Some(Dialog::Problems);
                }
            } else if !self.notice.is_empty() {
                txt(p, pos2(val.right() + 25., y), &self.notice, 13., false, SUB);
            } else if let Some(message) = &self.config_error {
                clipped(
                    p,
                    pos2(val.right() + 24., y),
                    message,
                    r.right() - val.right() - 235.,
                    font(12.5, false),
                    AMBER,
                );
            } else if self.report.entries.iter().any(|e| e.git.blocked()) {
                let count = self
                    .report
                    .entries
                    .iter()
                    .filter(|e| e.git.blocked())
                    .count();
                glyph(p, pos2(val.right() + 31., y), icon::LOCK_SIMPLE, 17., AMBER);
                txt(
                    p,
                    pos2(val.right() + 47., y),
                    &format!(
                        "{count} {}",
                        l.t("locked by Git protection", "durch Git-Schutz gesperrt")
                    ),
                    13.,
                    false,
                    SUB,
                );
            } else if let Some(tmpfs) = self.report.entries.iter().filter_map(|e| e.tmpfs).min() {
                glyph(p, pos2(val.right() + 30., y), icon::INFO, 17., ACCENT);
                clipped(
                    p,
                    pos2(val.right() + 46., y),
                    l.tmp_hint(tmpfs),
                    r.right() - val.right() - 258.,
                    font(12.5, false),
                    SUB,
                );
            }
        }
        let style =
            if self.selected.is_empty() || self.task.is_some() || self.config_error.is_some() {
                Style::Muted
            } else {
                Style::Primary
            };
        if button(
            ui,
            box_at(r.right() - 195., y - 21., 195., 42.),
            "trash",
            icon::TRASH,
            l.t("Move to trash", "In den Papierkorb"),
            style,
        )
        .clicked()
        {
            self.dialog = Some(Dialog::Review);
        }
    }

    fn modal(&mut self, ctx: &Context) {
        let Some(dialog) = self.dialog else {
            return;
        };
        let mut close = false;
        let area = Modal::new(Id::new("modal"))
            .frame(
                Frame::window(&ctx.style())
                    .inner_margin(24)
                    .corner_radius(16),
            )
            .backdrop_color(Color32::from_black_alpha(170));
        let response = area.show(ctx, |ui| {
            close = self.dialog_content(ui, dialog);
        });
        if close || response.should_close() {
            self.dialog = None;
        }
    }

    fn dialog_content(&mut self, ui: &mut Ui, dialog: Dialog) -> bool {
        let l = self.language;
        let mut close = false;
        ui.set_width(490.);
        ui.spacing_mut().button_padding = vec2(12., 7.);
        ui.spacing_mut().item_spacing.y = 12.;
        ui.horizontal(|ui| {
            ui.heading(match dialog {
                Dialog::Settings => l.t("Settings", "Einstellungen"),
                Dialog::Folders => l.t("Project folders", "Projektordner"),
                Dialog::Protected => l.t("Protected folders", "Geschützte Ordner"),
                Dialog::Review => l.t("Review selection", "Auswahl prüfen"),
                Dialog::Problems => l.t("Notices", "Hinweise"),
                Dialog::Detail(_) => "Details",
                Dialog::Help => l.t("Storage and activity", "Speicher und Aktivität"),
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(l.t("Close", "Schließen")).clicked() {
                    close = true;
                }
            });
        });
        ui.separator();
        match dialog {
            Dialog::Settings => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(l.t("Language", "Sprache")).color(ACCENT));
                    for (choice, label) in [
                        (Language::English, "English"),
                        (Language::German, "Deutsch"),
                    ] {
                        if ui.selectable_label(l == choice, label).clicked() && l != choice {
                            self.language = choice;
                            self.notice.clear();
                            self.save_settings();
                            self.reset_scroll = true;
                        }
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .button(format!(
                            "{} ({})",
                            l.t("Project folders", "Projektordner"),
                            self.roots.len()
                        ))
                        .clicked()
                    {
                        self.dialog = Some(Dialog::Folders);
                    }
                    if ui
                        .button(format!(
                            "{} ({})",
                            l.t("Protected folders", "Geschützte Ordner"),
                            self.protected.len()
                        ))
                        .clicked()
                    {
                        self.dialog = Some(Dialog::Protected);
                    }
                });
                ui.separator();
                let mut caches = self.caches;
                if ui
                    .checkbox(
                        &mut caches,
                        l.t(
                            "Include global package caches",
                            "Globale Paket-Caches einbeziehen",
                        ),
                    )
                    .changed()
                {
                    self.caches = caches;
                    self.reset_scope();
                    close = true;
                }
                ui.label(RichText::new(l.t("Also scan known cache locations in your home folder for tools such as npm, pip, Cargo and Gradle. This applies to every project folder.","Prüft auch bekannte Cache-Pfade im persönlichen Ordner, z. B. für npm, pip, Cargo und Gradle. Die Einstellung gilt unabhängig vom Projektordner.")).color(SUB));
                if ui
                    .button(l.t(
                        "How is storage calculated?",
                        "Wie wird der Speicher berechnet?",
                    ))
                    .clicked()
                {
                    self.dialog = Some(Dialog::Help);
                }
            }
            Dialog::Folders => {
                ui.label(l.t("Change a folder or add more. Each item is measured only once.","Ändere einen Ordner oder füge weitere hinzu. Jeder Fund wird nur einmal gezählt."));
                let (_, r) = ui.allocate_space(vec2(
                    ui.available_width(),
                    54. * self.roots.len().min(5) as f32,
                ));
                self.folder_list(ui, r, false);
                if ui
                    .add(Button::new(l.t("Add folders…", "Ordner hinzufügen…")).fill(PURPLE))
                    .clicked()
                {
                    self.pick(Pick::Add);
                }
                close = matches!(self.task, Some((Task::Pick, _)));
            }
            Dialog::Protected => {
                ui.label(l.t("Protected folders and their contents are excluded from scans and cleanup. After removing protection, scan again to include them.","Geschützte Ordner und ihre Inhalte werden beim Scannen und Bereinigen ausgelassen. Nach dem Aufheben des Schutzes bitte erneut scannen."));
                let mut remove = None;
                if self.protected.is_empty() {
                    ui.label(
                        RichText::new(l.t(
                            "No protected folders yet.",
                            "Noch keine geschützten Ordner.",
                        ))
                        .color(DIM),
                    );
                } else {
                    ScrollArea::vertical()
                        .id_salt("protected-list")
                        .max_height(240.)
                        .show(ui, |ui| {
                            for (i, path) in self.protected.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    let (_, row) =
                                        ui.allocate_space(vec2(ui.available_width() - 134., 34.));
                                    glyph(
                                        ui.painter(),
                                        row.left_center() + vec2(11., 0.),
                                        icon::SHIELD_CHECK,
                                        19.,
                                        ACCENT,
                                    );
                                    clipped(
                                        ui.painter(),
                                        row.left_center() + vec2(29., 0.),
                                        &self.path_label(path),
                                        row.width() - 30.,
                                        font(14., false),
                                        FG,
                                    );
                                    ui.interact(row, ui.id().with(i), Sense::hover())
                                        .on_hover_text(path.display().to_string());
                                    if ui.button(l.t("Unprotect", "Freigeben")).clicked() {
                                        remove = Some(i);
                                    }
                                });
                            }
                        });
                }
                if let Some(i) = remove {
                    self.protected.remove(i);
                    self.reset_scope();
                }
                if ui
                    .add(Button::new(l.t("Protect folders…", "Ordner schützen…")).fill(PURPLE))
                    .clicked()
                {
                    self.pick(Pick::Protect);
                    close = true;
                }
            }
            Dialog::Review => {
                let total = l.size(self.selected_entries().map(Entry::bytes).sum());
                let n = self.selected.len();
                ui.label(match l {
                    Language::English => format!(
                        "Move {n} {} to the trash (about {total})?",
                        if n == 1 { "folder" } else { "folders" }
                    ),
                    Language::German => format!(
                        "{n} Ordner mit insgesamt ca. {total} in den Papierkorb verschieben?"
                    ),
                });
                if let Some(tmpfs) = self.selected_entries().filter_map(|e| e.tmpfs).min() {
                    ui.label(RichText::new(l.tmp_hint(tmpfs)).color(ACCENT));
                }
                let high = self
                    .selected_entries()
                    .filter(|e| e.risk() == Risk::High)
                    .count();
                if high > 0 {
                    ui.label(
                        RichText::new(format!("{}  ·  {high}", l.t("High risk", "Hohes Risiko")))
                            .strong()
                            .color(Risk::High.color()),
                    );
                }
                ScrollArea::vertical()
                    .id_salt("review-paths")
                    .max_height(165.)
                    .show(ui, |ui| {
                        for e in self.selected_entries() {
                            ui.label(
                                RichText::new(format!(
                                    "{}   ·   {}",
                                    e.risk().label(l),
                                    e.path.display()
                                ))
                                .color(e.risk().color()),
                            )
                            .on_hover_text(e.risk_reason(l));
                        }
                    });
                ui.label(l.t("Check these folders for personal files. You may need to reinstall dependencies or rebuild projects later.","Prüfe, ob die Ordner eigene Dateien enthalten. Abhängigkeiten und Build-Ergebnisse müssen bei Bedarf neu erstellt werden."));
                ui.label(
                    RichText::new(l.t(
                        "Space is only freed when you empty the trash.",
                        "Platz wird erst frei, wenn du den Papierkorb leerst.",
                    ))
                    .color(AMBER),
                );
                ui.horizontal(|ui| {
                    if ui.button(l.t("Cancel", "Abbrechen")).clicked() {
                        close = true;
                    }
                    if ui
                        .add(
                            Button::new(l.t("Move to trash", "In den Papierkorb verschieben"))
                                .fill(PURPLE),
                        )
                        .clicked()
                    {
                        self.clean();
                        close = true;
                    }
                });
            }
            Dialog::Problems => {
                if self.report.skipped > 0 {
                    ui.label(format!(
                        "{}  {}",
                        l.t(
                            "Skipped paths (first 15 shown)",
                            "Übersprungene Pfade (maximal 15 angezeigt)"
                        ),
                        self.report.skipped
                    ));
                }
                ScrollArea::vertical().max_height(290.).show(ui, |ui| {
                    for error in self.errors.iter().chain(&self.report.errors) {
                        ui.label(error);
                    }
                });
            }
            Dialog::Detail(i) => {
                let Some(e) = self.report.entries.get(i) else {
                    return true;
                };
                ui.label(
                    RichText::new(format!(
                        "{}   ·   {}",
                        l.category(e.kind),
                        l.size(e.bytes())
                    ))
                    .color(ACCENT),
                );
                ui.label(e.path.display().to_string());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} · {}", l.t("Risk", "Risiko"), e.risk().label(l)))
                            .strong()
                            .color(e.risk().color()),
                    );
                    ui.separator();
                    ui.label(RichText::new(e.git.label(l)).color(if e.git.blocked() {
                        AMBER
                    } else {
                        SUB
                    }));
                });
                ui.label(e.risk_reason(l));
                let time: DateTime<Local> = e.active.into();
                ui.label(format!(
                    "{} {}",
                    l.t(
                        "Project or cache last modified on",
                        "Letzte Änderung im Projekt oder Cache am"
                    ),
                    time.format(l.t("%b %d, %Y at %H:%M", "%d.%m.%Y um %H:%M"))
                ));
                if let Some(tmpfs) = e.tmpfs {
                    ui.label(RichText::new(l.tmp_hint(tmpfs)).color(ACCENT));
                }
                ui.horizontal(|ui| {
                    if ui.button(l.t("Copy path", "Pfad kopieren")).clicked() {
                        ui.ctx().copy_text(e.path.to_string_lossy().to_string());
                    }
                    if ui.button(l.t("Open folder", "Ordner öffnen")).clicked() {
                        match Command::new("xdg-open").arg(&e.path).spawn() {
                            Ok(mut child) => {
                                thread::spawn(move || child.wait());
                                close = true;
                            }
                            Err(e) => {
                                self.errors.push(e.to_string());
                                self.dialog = Some(Dialog::Problems);
                            }
                        }
                    }
                });
                let protect_label = if e.kind == Kind::Package {
                    l.t("Protect this cache", "Diesen Cache schützen")
                } else {
                    l.t("Protect this project", "Dieses Projekt schützen")
                };
                ui.separator();
                ui.label(RichText::new(self.path_label(&e.project)).color(SUB));
                if ui.add(Button::new(protect_label).fill(PURPLE)).clicked() {
                    self.protect(vec![e.project.clone()]);
                    close = true;
                }
            }
            Dialog::Help => {
                ui.label(l.t("Reclaimable space excludes locked folders. Category totals and the map show all results. Protected projects are skipped entirely.","Gesperrte Ordner zählen nicht zum freigebbaren Speicher. Kategorien und Karte zeigen alle Funde. Geschützte Projekte werden übersprungen."));
                ui.label(l.t("Git-tracked folders and failed Git checks block cleanup. Risk estimates how hard a folder may be to recreate. See details for the reason.","Bei versionierten Dateien oder fehlgeschlagener Git-Prüfung ist die Bereinigung gesperrt. Das Risiko schätzt den Aufwand für die Wiederherstellung. Die Details erklären die Einstufung."));
                ui.label(l.t("The estimate adds up allocated filesystem blocks and excludes files with hard links outside each folder. Snapshots and shared blocks may reduce the space you recover.","Die Schätzung addiert belegte Dateisystemblöcke. Hardlinks mit Verweisen außerhalb eines Fundes zählen nicht mit. Gemeinsame Blöcke und Snapshots können den tatsächlich frei werdenden Platz verringern."));
                ui.label(l.t("Last activity is the most recent change found in the project or its artifacts. Reading files alone does not count.","Die letzte Aktivität entspricht der neuesten gefundenen Dateiänderung in einem Projekt oder seinen Artefakten. Reines Lesen bleibt unberücksichtigt."));
                ui.label(l.t("Projects are marked inactive after 90 days without changes. Global package caches are counted separately. The overview always covers the entire scan, even when filters are active.","Nach 90 Tagen ohne Änderung gilt ein Projekt als inaktiv. Globale Paket-Caches zählen separat. Die Übersicht zeigt auch bei aktiven Filtern den gesamten Scan."));
                ui.label(
                    RichText::new(l.t(
                        "The app never empties the trash.",
                        "Die App leert den Papierkorb nie selbst.",
                    ))
                    .color(ACCENT),
                );
            }
        }

        close
    }
}
