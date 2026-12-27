use crate::scan::Kind;
use eframe::egui::{self, *};
use egui_phosphor::regular as icon;
use std::f32::consts::{FRAC_PI_2, TAU};

pub const BG: Color32 = c(0x0d0d12);
pub const PANEL: Color32 = c(0x17171f);
pub const EDGE: Color32 = c(0x2d2c38);
pub const FG: Color32 = c(0xf6f5fc);
pub const SUB: Color32 = c(0xbab9cc);
pub const DIM: Color32 = c(0x9392a8);
pub const ACCENT: Color32 = c(0xbc9aff);
pub const PURPLE: Color32 = c(0x8548ed);
pub const AMBER: Color32 = c(0xffbf78);

pub const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let v = |x: u8, y: u8| (x as f32 * (1. - t) + y as f32 * t) as u8;
    Color32::from_rgb(v(a.r(), b.r()), v(a.g(), b.g()), v(a.b(), b.b()))
}

pub fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    for (name, data) in [
        ("inter", &include_bytes!("../assets/Inter-Regular.ttf")[..]),
        (
            "strong",
            &include_bytes!("../assets/Inter-SemiBold.ttf")[..],
        ),
        ("icons", egui_phosphor::Variant::Regular.font_bytes()),
    ] {
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(data).into());
        let mut keys = fonts.families[&FontFamily::Proportional].clone();
        keys.insert(0, name.into());
        fonts.families.insert(FontFamily::Name(name.into()), keys);
    }
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "inter".into());
    ctx.set_fonts(fonts);
    ctx.set_visuals(Visuals::dark());
    ctx.style_mut(|s| {
        s.visuals.override_text_color = Some(FG);
        s.visuals.widgets.inactive.corner_radius = 7.into();
        s.visuals.widgets.hovered.corner_radius = 7.into();
        s.visuals.widgets.active.corner_radius = 7.into();
        s.visuals.widgets.inactive.weak_bg_fill = c(0x343243);
        s.visuals.widgets.hovered.weak_bg_fill = c(0x44385e);
        s.visuals.selection.bg_fill = PURPLE;
        s.visuals.window_fill = c(0x20202b);
        s.visuals.window_stroke = Stroke::new(1_f32, c(0x383748));
        s.visuals.widgets.hovered.bg_fill = c(0x383148);
        s.visuals.widgets.inactive.bg_fill = c(0x2b2a37);
        s.visuals.widgets.active.bg_fill = PURPLE;
        s.spacing.item_spacing = vec2(8., 6.);
        s.spacing.interact_size.y = 30.;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        s.text_styles.insert(TextStyle::Heading, font(20., true));
    });
}
pub fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, FontFamily::Name("strong".into()))
    } else {
        FontId::proportional(size)
    }
}
pub fn txt(p: &Painter, pos: Pos2, s: &str, size: f32, bold: bool, color: Color32) -> Rect {
    p.text(pos, Align2::LEFT_CENTER, s, font(size, bold), color)
}
pub fn center(p: &Painter, pos: Pos2, s: &str, size: f32, bold: bool, color: Color32) {
    p.text(pos, Align2::CENTER_CENTER, s, font(size, bold), color);
}
pub fn glyph(p: &Painter, pos: Pos2, s: &str, size: f32, color: Color32) {
    p.text(
        pos,
        Align2::CENTER_CENTER,
        s,
        FontId::new(size, FontFamily::Name("icons".into())),
        color,
    );
}
pub fn box_at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn panel(p: &Painter, r: Rect, radius: u8, bg: Color32, edge: Color32) {
    p.rect(r, radius, bg, Stroke::new(1_f32, edge), StrokeKind::Inside);
}

impl Kind {
    pub fn color(self) -> Color32 {
        match self {
            Self::Node => c(0xa579ff),
            Self::Rust => c(0xff946b),
            Self::Python => c(0x62baff),
            Self::Build => c(0x50d4ba),
            Self::Package => c(0xe782c7),
        }
    }

    pub fn symbol(self, p: &Painter, at: Pos2) {
        let color = self.color();
        p.rect_filled(
            Rect::from_center_size(at, vec2(36., 36.)),
            10,
            mix(PANEL, color, 0.12),
        );
        let poly = |n: i32, r: f32| {
            (0..n)
                .map(|i| at + Vec2::angled(TAU * i as f32 / n as f32 - FRAC_PI_2) * r)
                .collect::<Vec<_>>()
        };
        match self {
            Self::Node => {
                p.add(Shape::closed_line(
                    poly(6, 12.),
                    Stroke::new(1.7_f32, color),
                ));
                center(p, at, "JS", 10., true, color);
            }
            Self::Rust => {
                for i in 0..16 {
                    let v = Vec2::angled(TAU * i as f32 / 16.);
                    p.line_segment([at + v * 9., at + v * 11.7], Stroke::new(2_f32, color));
                }
                p.circle_stroke(at, 9.3, Stroke::new(1.7_f32, color));
                center(p, at, "R", 14., true, color);
            }
            Self::Python => {
                for d in [1., -1.] {
                    let a = at + vec2(1., -6.) * d;
                    p.rect_filled(Rect::from_center_size(a, vec2(12., 10.)), 3, color);
                    p.rect_filled(
                        Rect::from_center_size(at + vec2(-7.8, -1.) * d, vec2(6., 10.)),
                        3,
                        color,
                    );
                    p.rect_filled(
                        Rect::from_center_size(at + vec2(-4., -3.5) * d, vec2(9., 5.)),
                        1,
                        color,
                    );
                    p.circle_filled(at + vec2(-1.6, -8.) * d, 1.15, PANEL);
                }
            }
            Self::Build => glyph(p, at, icon::HAMMER, 23., color),
            Self::Package => glyph(p, at, icon::PACKAGE, 24., color),
        }
    }
}

pub fn logo(p: &Painter, at: Pos2) {
    for i in (0..3).rev() {
        let y = at.y - 8. + 8. * i as f32;
        let points =
            [(0., -9.), (18., 0.), (0., 9.), (-18., 0.)].map(|(x, dy)| pos2(at.x + x, y + dy));
        p.add(Shape::convex_polygon(
            points.to_vec(),
            [c(0xc395ff), c(0x9e62ff), c(0x7233da)][i],
            Stroke::new(1.8_f32, BG),
        ));
    }
}

pub fn app_icon() -> egui::IconData {
    let mut rgba = Vec::new();
    for y in 0..128_i32 {
        for x in 0..128_i32 {
            let mut color = Color32::TRANSPARENT;
            for (dy, tint) in [(90, 0x7433dc), (64, 0x9b58ff), (38, 0xc395ff)] {
                let r = (x - 64).abs() + 2 * (y - dy).abs();
                if r < 67 {
                    color = Color32::TRANSPARENT;
                }
                if r < 59 {
                    color = c(tint);
                }
            }
            rgba.extend(color.to_array());
        }
    }
    egui::IconData {
        rgba,
        width: 128,
        height: 128,
    }
}

pub fn donut(p: &Painter, at: Pos2, totals: &[u64; 5], count: usize, label: &str) {
    let total: u64 = totals.iter().sum();
    p.circle_stroke(at, 56., Stroke::new(13_f32, EDGE));
    let mut start = -FRAC_PI_2;
    for k in Kind::ALL {
        let n = totals[k as usize];
        if n == 0 {
            continue;
        }
        let sweep = TAU * (n as f32 / total as f32);
        let gap = if n == total {
            0.
        } else {
            0.035_f32.min(sweep * 0.15)
        };
        let steps = (sweep * 32.).ceil() as usize;
        let points = (0..=steps)
            .map(|i| {
                at + Vec2::angled(start + gap + (sweep - 2. * gap) * i as f32 / steps as f32) * 56.
            })
            .collect();
        p.add(Shape::line(points, Stroke::new(13_f32, k.color())));
        start += sweep;
    }
    center(p, at - vec2(0., 9.), &count.to_string(), 25., true, FG);
    center(p, at + vec2(0., 15.), label, 13., false, SUB);
}

fn surface(p: &Painter, points: &[Pos2], colors: &[Color32]) {
    let mut mesh = Mesh::default();
    for (&pt, &color) in points.iter().zip(colors) {
        mesh.colored_vertex(pt, color);
    }
    for i in 2..points.len() as u32 {
        mesh.add_triangle(0, i - 1, i);
    }
    p.add(Shape::mesh(mesh));
}

// A small isometric illustration drawn at the window's native resolution.
pub fn hero(p: &Painter, r: Rect) {
    panel(p, r, 17, c(0x1d172e), c(0x40305c));
    let at = r.right_center() - vec2((r.width() * 0.21).min(114.), 0.);
    let p = &p.with_clip_rect(r.shrink(2.));
    for n in (1..=35).rev() {
        p.circle_filled(
            at,
            n as f32 * 4.8,
            Color32::from_rgba_unmultiplied(128, 54, 252, 4),
        );
    }
    let grid = Color32::from_rgba_unmultiplied(164, 117, 255, 36);
    for i in -6..=6 {
        let origin = at + vec2(0., i as f32 * 21.);
        for d in [-0.5, 0.5] {
            p.line_segment(
                [origin - vec2(210., 210. * d), origin + vec2(145., 145. * d)],
                Stroke::new(0.7_f32, grid),
            );
        }
    }
    for (x, y) in [
        (-105., -52.),
        (86., 43.),
        (-126., 42.),
        (64., -52.),
        (-43., 63.),
        (21., -73.),
    ] {
        let pt = at + vec2(x, y);
        p.circle_filled(pt, 4., Color32::from_rgba_unmultiplied(158, 90, 255, 52));
        p.circle_filled(pt, 1.6, c(0xb689ff));
    }
    let fade = at.x - 84.;
    let bg = c(0x1d172e);
    surface(
        p,
        &[
            pos2(fade - 138., r.top()),
            pos2(fade, r.top()),
            pos2(fade, r.bottom()),
            pos2(fade - 138., r.bottom()),
        ],
        &[bg, Color32::TRANSPARENT, Color32::TRANSPARENT, bg],
    );
    for i in (0..3).rev() {
        let mid = at + vec2(0., (i as f32 - 1.) * 22. - 6.);
        let top = mid - vec2(0., 32.);
        let b = mid + vec2(0., 32.);
        let l = mid - vec2(65., 0.);
        let right = mid + vec2(65., 0.);
        let h = vec2(0., 13.);
        let glow = if i == 0 { 0xb187ff } else { 0x9252ff };
        surface(
            p,
            &[l, b, b + h, l + h],
            &[c(0x5830b4), c(0x9c5aff), c(0x6024cf), c(0x361374)],
        );
        surface(
            p,
            &[right, b, b + h, right + h],
            &[c(0x39166a), c(0x6a2edf), c(0x381582), c(0x2d1256)],
        );
        surface(
            p,
            &[top, right, b, l],
            &[c(0x7541e8), c(0x6029d1), c(glow), c(0xa276ff)],
        );
        p.add(Shape::closed_line(
            vec![top, right, b, l],
            Stroke::new(1.2_f32, c(0xceafff)),
        ));
        p.add(Shape::line(
            vec![l + h, b + h, right + h],
            Stroke::new(1.1_f32, c(0x9153ff)),
        ));
        p.line_segment([b, b + h], Stroke::new(1_f32, c(0xbd90ff)));
        for j in 0..3 {
            let x = 37. + j as f32 * 6.;
            p.circle_filled(mid + vec2(-x, 38. - x * 0.5), 1.45, c(0xefe3ff));
        }
    }
    let code = at - vec2(0., 28.);
    for sign in [-1., 1.] {
        let pts = [(13., -7.), (26., 0.), (13., 7.)].map(|(x, y)| code + vec2(x * sign, y));
        p.add(Shape::line(pts.to_vec(), Stroke::new(3.8_f32, FG)));
    }
    p.line_segment(
        [code + vec2(-6., 10.), code + vec2(6., -10.)],
        Stroke::new(3.8_f32, FG),
    );
}
