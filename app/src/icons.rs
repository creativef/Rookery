// Rookery — our own icon set, drawn from scratch in code.
//
// Nothing here is traced, copied or lifted from any other app. Every glyph is
// built out of arcs, dots and soft segments in a "rounded instrument" style:
// curved bodies, a solid dot where an eye or pivot would be, and open ends.
// That gives the app a recognisable family of marks that is nobody else's.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    // brand + navigation
    Perch,
    Nest,
    Gauge,
    Tray,
    Download,
    /// An arrow rising out of a tray: bring something in.
    Upload,
    /// A room's board: three notes pinned in a frame.
    Board,
    Crossing,
    /// Channels: two speech bubbles, one answering the other.
    Room,
    Viewfinder,
    Spark,
    Cog,
    /// Settings: three sliders, each with its knob.
    Sliders,
    /// Back: an arrow pointing left.
    Back,
    Bell,
    /// Help: a question mark in a ring.
    Help,
    /// Copy: two sheets, one over the other.
    Copy,
    /// Quote in reply: a bar and two lines beside it.
    Quote,
    /// Schedule: a clock face.
    Clock,
    /// Search: a lens with its handle.
    Search,
    // actions
    Pause,
    Play,
    Stop,
    Send,
    Plus,
    Check,
    Archive,
    Restore,
    Chevron,
    Paperclip,
    /// Dictation: a microphone.
    Mic,
    Picture,
    Cross,
    Quill,
    Dot,
    /// Three dots: more actions.
    More,
    /// A good answer: a thumb up.
    ThumbUp,
    /// Not right: a thumb down.
    ThumbDown,
    // provider marks
    Sol,
    Lumen,
    Verse,
    Halo,
    Kite,
    Lantern,
    Ember,
    Local,
    Custom,
}

fn sq(rect: Rect) -> Rect {
    let s = rect.width().min(rect.height());
    Rect::from_center_size(rect.center(), Vec2::splat(s))
}

fn arc(center: Pos2, radius: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    let mut v = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = a0 + (a1 - a0) * (i as f32 / n as f32);
        v.push(egui::pos2(
            center.x + radius * t.cos(),
            center.y + radius * t.sin(),
        ));
    }
    v
}

/// Draw a polyline with round-looking caps (a dot at each end and each corner).
fn stroke_path(painter: &Painter, pts: &[Pos2], width: f32, color: Color32, closed: bool) {
    if pts.len() < 2 {
        return;
    }
    let st = Stroke::new(width, color);
    if closed {
        let mut v = pts.to_vec();
        v.push(pts[0]);
        painter.add(Shape::line(v, st));
        painter.circle_filled(pts[0], width * 0.5, color);
    } else {
        painter.add(Shape::line(pts.to_vec(), st));
        painter.circle_filled(pts[0], width * 0.5, color);
        painter.circle_filled(*pts.last().unwrap(), width * 0.5, color);
    }
}

/// Draw an icon centred in `rect`. `weight` 1.0 is the normal line weight.
pub fn draw(painter: &Painter, rect: Rect, icon: Icon, color: Color32, weight: f32) {
    let r = sq(rect);
    let s = r.width();
    let p = |x: f32, y: f32| egui::pos2(r.left() + x * s, r.top() + y * s);
    let w = (s * 0.088 * weight).max(1.2);
    let c = r.center();
    let t = Stroke::new(w, color);

    match icon {
        Icon::Perch => {
            // a cradle arc with a perched dot above it: the house mark
            stroke_path(painter, &arc(p(0.5, 0.60), s * 0.34, 0.05, std::f32::consts::PI - 0.05, 24), w, color, false);
            stroke_path(painter, &[p(0.5, 0.60), p(0.5, 0.86)], w, color, false);
            painter.circle_filled(p(0.5, 0.27), s * 0.135, color);
        }
        Icon::Nest => {
            stroke_path(painter, &arc(c, s * 0.36, -2.5, 2.5, 28), w, color, false);
            painter.circle_filled(p(0.36, 0.42), s * 0.075, color);
            painter.circle_filled(p(0.63, 0.38), s * 0.055, color);
            painter.circle_filled(p(0.50, 0.62), s * 0.045, color);
        }
        Icon::Search => {
            painter.circle_stroke(p(0.44, 0.44), s * 0.25, t);
            stroke_path(painter, &[p(0.63, 0.63), p(0.83, 0.83)], w, color, false);
        }
        Icon::Clock => {
            // a round face with the hands at ten past two
            painter.circle_stroke(p(0.5, 0.5), s * 0.34, t);
            stroke_path(painter, &[p(0.5, 0.30), p(0.5, 0.5), p(0.65, 0.58)], w, color, false);
        }
        Icon::Gauge => {
            stroke_path(painter, &arc(p(0.5, 0.62), s * 0.34, std::f32::consts::PI + 0.2, -0.2, 26), w, color, false);
            stroke_path(painter, &[p(0.5, 0.62), p(0.68, 0.40)], w, color, false);
            painter.circle_filled(p(0.5, 0.62), s * 0.065, color);
        }
        Icon::Download => {
            // an arrow dropping into an open tray
            stroke_path(painter, &[p(0.50, 0.16), p(0.50, 0.60)], w, color, false);
            stroke_path(painter, &[p(0.32, 0.44), p(0.50, 0.62), p(0.68, 0.44)], w, color, false);
            stroke_path(painter, &[p(0.20, 0.62), p(0.20, 0.82), p(0.80, 0.82), p(0.80, 0.62)], w, color, false);
        }
        Icon::Upload => {
            // an arrow rising out of an open tray
            stroke_path(painter, &[p(0.50, 0.62), p(0.50, 0.18)], w, color, false);
            stroke_path(painter, &[p(0.32, 0.36), p(0.50, 0.18), p(0.68, 0.36)], w, color, false);
            stroke_path(painter, &[p(0.20, 0.62), p(0.20, 0.82), p(0.80, 0.82), p(0.80, 0.62)], w, color, false);
        }
        Icon::Board => {
            let f = Rect::from_min_max(p(0.14, 0.18), p(0.86, 0.82));
            painter.rect_stroke(f, egui::Rounding::same(s * 0.10), t);
            // three short notes at different heights, each with its pin
            for (x, y) in [(0.30, 0.38), (0.50, 0.50), (0.70, 0.34)] {
                stroke_path(painter, &[p(x, y), p(x, y + 0.22)], w * 1.6, color, false);
                painter.circle_filled(p(x, y - 0.06), s * 0.04, color);
            }
        }
        Icon::Tray => {
            stroke_path(painter, &[p(0.22, 0.26), p(0.78, 0.26)], w, color, false);
            stroke_path(painter, &[p(0.30, 0.48), p(0.70, 0.48)], w, color, false);
            stroke_path(painter, &[p(0.40, 0.70), p(0.60, 0.70)], w, color, false);
        }
        Icon::Crossing => {
            stroke_path(painter, &[p(0.20, 0.78), p(0.50, 0.50), p(0.80, 0.22)], w, color, false);
            stroke_path(painter, &[p(0.20, 0.22), p(0.50, 0.50), p(0.80, 0.78)], w, color, false);
        }
        Icon::Room => {
            // the front bubble, with its tail at the lower left
            let front = Rect::from_min_max(p(0.10, 0.30), p(0.66, 0.72));
            painter.rect_stroke(front, egui::Rounding::same(s * 0.14), t);
            stroke_path(painter, &[p(0.22, 0.72), p(0.17, 0.86), p(0.36, 0.72)], w, color, false);
            // the answering bubble behind it, only its visible edge
            stroke_path(painter, &[p(0.34, 0.30), p(0.34, 0.24), p(0.40, 0.14), p(0.80, 0.14), p(0.88, 0.22), p(0.88, 0.48), p(0.80, 0.56), p(0.66, 0.56)], w, color, false);
            painter.circle_filled(p(0.26, 0.51), s * 0.045, color);
            painter.circle_filled(p(0.38, 0.51), s * 0.045, color);
            painter.circle_filled(p(0.50, 0.51), s * 0.045, color);
        }
        Icon::Viewfinder => {
            let frame = Rect::from_min_max(p(0.16, 0.22), p(0.84, 0.80));
            painter.rect_stroke(frame, egui::Rounding::same(s * 0.10), t);
            stroke_path(painter, &[p(0.16, 0.36), p(0.84, 0.36)], w * 0.85, color, false);
            painter.circle_stroke(p(0.62, 0.62), s * 0.13, Stroke::new(w * 0.9, color));
            stroke_path(painter, &[p(0.71, 0.71), p(0.82, 0.82)], w * 0.9, color, false);
        }
        Icon::Spark => {
            let pts = vec![
                p(0.50, 0.06),
                p(0.61, 0.39),
                p(0.94, 0.50),
                p(0.61, 0.61),
                p(0.50, 0.94),
                p(0.39, 0.61),
                p(0.06, 0.50),
                p(0.39, 0.39),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Cog => {
            painter.circle_stroke(c, s * 0.27, Stroke::new(w, color));
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::TAU / 6.0 + 0.26;
                let a0 = p(0.5 + 0.34 * a.cos(), 0.5 + 0.34 * a.sin());
                let a1 = p(0.5 + 0.46 * a.cos(), 0.5 + 0.46 * a.sin());
                stroke_path(painter, &[a0, a1], w * 0.9, color, false);
            }
            painter.circle_filled(c, s * 0.075, color);
        }
        Icon::Sliders => {
            for (k, knob) in [(0.28, 0.36), (0.50, 0.64), (0.72, 0.42)] {
                stroke_path(painter, &[p(0.18, k), p(0.82, k)], w * 0.9, color, false);
                painter.circle_filled(p(knob, k), s * 0.085, color);
            }
        }
        Icon::Back => {
            stroke_path(painter, &[p(0.78, 0.50), p(0.24, 0.50)], w, color, false);
            stroke_path(painter, &[p(0.46, 0.28), p(0.24, 0.50), p(0.46, 0.72)], w, color, false);
        }
        Icon::Bell => {
            let mut pts = arc(p(0.5, 0.52), s * 0.30, std::f32::consts::PI, std::f32::consts::TAU, 22);
            pts.push(p(0.80, 0.66));
            pts.push(p(0.20, 0.66));
            stroke_path(painter, &pts, w, color, false);
            painter.circle_filled(p(0.5, 0.78), s * 0.070, color);
        }
        Icon::Pause => {
            painter.rect_filled(Rect::from_min_max(p(0.30, 0.22), p(0.43, 0.78)), egui::Rounding::same(s * 0.05), color);
            painter.rect_filled(Rect::from_min_max(p(0.57, 0.22), p(0.70, 0.78)), egui::Rounding::same(s * 0.05), color);
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![p(0.34, 0.20), p(0.80, 0.50), p(0.34, 0.80)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Stop => {
            painter.rect_filled(Rect::from_min_max(p(0.28, 0.28), p(0.72, 0.72)), egui::Rounding::same(s * 0.09), color);
        }
        Icon::Send => {
            stroke_path(painter, &[p(0.16, 0.80), p(0.80, 0.42)], w, color, false);
            stroke_path(painter, &[p(0.52, 0.20), p(0.82, 0.40), p(0.58, 0.62)], w * 0.95, color, false);
        }
        Icon::Plus => {
            stroke_path(painter, &[p(0.24, 0.50), p(0.76, 0.50)], w, color, false);
            stroke_path(painter, &[p(0.50, 0.24), p(0.50, 0.76)], w, color, false);
        }
        Icon::Check => {
            stroke_path(painter, &[p(0.22, 0.54), p(0.42, 0.74), p(0.80, 0.28)], w, color, false);
        }
        Icon::Archive => {
            let lid = Rect::from_min_max(p(0.22, 0.30), p(0.78, 0.42));
            painter.rect_stroke(lid, egui::Rounding::same(s * 0.05), t);
            stroke_path(painter, &[p(0.26, 0.42), p(0.26, 0.78), p(0.74, 0.78), p(0.74, 0.42)], w, color, false);
            stroke_path(painter, &[p(0.42, 0.58), p(0.58, 0.58)], w * 0.85, color, false);
        }
        Icon::Restore => {
            // a circle turning back on itself, open at the upper left, with a
            // solid arrow head (the old hook read as a euro sign)
            let c = p(0.5, 0.52);
            let r = s * 0.27;
            let t0: f32 = -2.0;
            stroke_path(painter, &arc(c, r, t0, t0 + 5.0, 22), w, color, false);
            let tip = egui::pos2(c.x + r * t0.cos(), c.y + r * t0.sin());
            let d = egui::vec2(t0.sin(), -t0.cos());
            let n = egui::vec2(-d.y, d.x);
            let h = s * 0.16;
            painter.add(Shape::convex_polygon(vec![tip + d * h * 0.6, tip - d * h * 0.5 + n * h * 0.6, tip - d * h * 0.5 - n * h * 0.6], color, Stroke::NONE));
        }
        Icon::Chevron => {
            stroke_path(painter, &[p(0.40, 0.28), p(0.62, 0.50), p(0.40, 0.72)], w, color, false);
        }
        Icon::Paperclip => {
            // a clip: up the right, round the bottom, up the left, round the top, down inside
            let pi = std::f32::consts::PI;
            let mut v = vec![p(0.66, 0.32), p(0.66, 0.66)];
            v.extend(arc(p(0.50, 0.66), s * 0.16, 0.0, pi, 14));
            v.push(p(0.34, 0.26));
            v.extend(arc(p(0.445, 0.26), s * 0.105, pi, 2.0 * pi, 12));
            v.push(p(0.55, 0.62));
            stroke_path(painter, &v, w * 0.9, color, false);
        }
        Icon::Mic => {
            let pi = std::f32::consts::PI;
            let head = Rect::from_min_max(p(0.38, 0.12), p(0.62, 0.58));
            painter.rect_stroke(head, egui::Rounding::same(s * 0.12), t);
            stroke_path(painter, &arc(p(0.50, 0.46), s * 0.22, 0.0, pi, 14), w * 0.9, color, false);
            stroke_path(painter, &[p(0.50, 0.68), p(0.50, 0.86)], w * 0.9, color, false);
            stroke_path(painter, &[p(0.38, 0.86), p(0.62, 0.86)], w * 0.9, color, false);
        }
        Icon::Cross => {
            stroke_path(painter, &[p(0.32, 0.32), p(0.68, 0.68)], w, color, false);
            stroke_path(painter, &[p(0.68, 0.32), p(0.32, 0.68)], w, color, false);
        }
        Icon::Picture => {
            let f = Rect::from_min_max(p(0.18, 0.24), p(0.82, 0.76));
            painter.rect_stroke(f, egui::Rounding::same(s * 0.09), t);
            painter.circle_filled(p(0.36, 0.38), s * 0.055, color);
            stroke_path(painter, &[p(0.22, 0.70), p(0.44, 0.48), p(0.60, 0.64)], w * 0.9, color, false);
        }
        Icon::Quill => {
            stroke_path(painter, &[p(0.26, 0.76), p(0.72, 0.24)], w, color, false);
            stroke_path(painter, &arc(p(0.60, 0.36), s * 0.22, 2.4, 5.6, 16), w * 0.85, color, false);
            stroke_path(painter, &[p(0.22, 0.80), p(0.40, 0.62)], w * 0.85, color, false);
        }
        Icon::Dot => {
            painter.circle_filled(c, s * 0.16, color);
        }
        Icon::Copy => {
            let back = egui::Rect::from_min_max(p(0.20, 0.20), p(0.62, 0.66));
            let front = egui::Rect::from_min_max(p(0.38, 0.36), p(0.80, 0.82));
            painter.rect_stroke(back, egui::Rounding::same(s * 0.06), t);
            painter.rect_filled(front, egui::Rounding::same(s * 0.06), Color32::TRANSPARENT);
            painter.rect_stroke(front, egui::Rounding::same(s * 0.06), t);
        }
        Icon::ThumbUp | Icon::ThumbDown => {
            // a cuff and a hand with the thumb raised; down is the same, flipped
            let f = |x: f32, y: f32| if icon == Icon::ThumbUp { p(x, y) } else { p(x, 1.0 - y) };
            let cuff = [f(0.16, 0.46), f(0.30, 0.46), f(0.30, 0.84), f(0.16, 0.84)];
            stroke_path(painter, &cuff, w, color, true);
            let hand = [f(0.36, 0.84), f(0.36, 0.48), f(0.48, 0.18), f(0.57, 0.22), f(0.55, 0.42), f(0.80, 0.42), f(0.84, 0.50), f(0.76, 0.84)];
            stroke_path(painter, &hand, w, color, true);
        }
        Icon::Quote => {
            stroke_path(painter, &[p(0.24, 0.22), p(0.24, 0.78)], w * 1.3, color, false);
            stroke_path(painter, &[p(0.40, 0.36), p(0.80, 0.36)], w, color, false);
            stroke_path(painter, &[p(0.40, 0.64), p(0.70, 0.64)], w, color, false);
        }
        Icon::Help => {
            painter.circle_stroke(c, s * 0.40, t);
            let mut q = arc(egui::pos2(c.x, c.y - s * 0.08), s * 0.13, std::f32::consts::PI, std::f32::consts::PI * 2.35, 10);
            q.push(egui::pos2(c.x, c.y + s * 0.10));
            stroke_path(painter, &q, w, color, false);
            painter.circle_filled(egui::pos2(c.x, c.y + s * 0.24), s * 0.04, color);
        }
        Icon::More => {
            for k in [-1.0_f32, 0.0, 1.0] {
                painter.circle_filled(egui::pos2(c.x + k * s * 0.3, c.y), s * 0.085, color);
            }
        }
        Icon::Sol => {
            painter.circle_stroke(c, s * 0.22, Stroke::new(w, color));
            painter.circle_filled(c, s * 0.075, color);
        }
        Icon::Lumen => {
            painter.circle_stroke(c, s * 0.15, Stroke::new(w * 0.9, color));
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                stroke_path(
                    painter,
                    &[
                        p(0.5 + 0.28 * a.cos(), 0.5 + 0.28 * a.sin()),
                        p(0.5 + 0.42 * a.cos(), 0.5 + 0.42 * a.sin()),
                    ],
                    w * 0.85,
                    color,
                    false,
                );
            }
        }
        Icon::Verse => {
            stroke_path(painter, &[p(0.5, 0.18), p(0.82, 0.78), p(0.18, 0.78)], w, color, true);
            painter.circle_filled(p(0.5, 0.58), s * 0.06, color);
        }
        Icon::Halo => {
            stroke_path(painter, &arc(c, s * 0.34, 0.3, 5.9, 20), w, color, false);
            stroke_path(painter, &arc(c, s * 0.18, 0.9, 5.3, 16), w * 0.85, color, false);
        }
        Icon::Kite => {
            stroke_path(painter, &[p(0.5, 0.12), p(0.82, 0.46), p(0.5, 0.86), p(0.18, 0.46)], w, color, true);
            stroke_path(painter, &[p(0.18, 0.46), p(0.82, 0.46)], w * 0.7, color, false);
        }
        Icon::Lantern => {
            let body = Rect::from_min_max(p(0.30, 0.32), p(0.70, 0.82));
            painter.rect_stroke(body, egui::Rounding::same(s * 0.10), t);
            stroke_path(painter, &arc(p(0.5, 0.32), s * 0.12, std::f32::consts::PI, std::f32::consts::TAU, 10), w * 0.85, color, false);
            painter.circle_filled(p(0.5, 0.58), s * 0.075, color);
        }
        Icon::Ember => {
            let mut pts = arc(p(0.5, 0.60), s * 0.28, std::f32::consts::PI * 0.75, std::f32::consts::PI * 2.15, 18);
            pts.push(p(0.5, 0.18));
            stroke_path(painter, &pts, w, color, false);
            painter.circle_filled(p(0.5, 0.62), s * 0.08, color);
        }
        Icon::Local => {
            for i in 0..3 {
                let y = 0.30 + i as f32 * 0.18;
                let f = Rect::from_min_max(p(0.24, y - 0.055), p(0.76, y + 0.055));
                painter.rect_stroke(f, egui::Rounding::same(s * 0.05), Stroke::new(w * 0.85, color));
                painter.circle_filled(p(0.34, y), s * 0.032, color);
            }
        }
        Icon::Custom => {
            let mut pts = Vec::new();
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::TAU / 6.0 + 0.52;
                pts.push(p(0.5 + 0.32 * a.cos(), 0.5 + 0.32 * a.sin()));
            }
            stroke_path(painter, &pts, w, color, true);
            painter.circle_filled(c, s * 0.065, color);
        }
    }
}

/// An icon plus a label, laid out horizontally. Used for buttons in our own style.
pub fn glyph_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    tint: Color32,
    fill: Color32,
    enabled: bool,
) -> egui::Response {
    let text_col = if enabled { tint } else { crate::theme::DIM() };
    let galley_text = egui::WidgetText::from(egui::RichText::new(label).color(text_col).size(crate::theme::ts(13.0)));
    let galley = galley_text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    let icon_w = 15.0;
    let pad = egui::vec2(10.0, 6.0);
    let gap = if label.is_empty() { 0.0 } else { 6.0 };
    // at least the row's button width, so buttons set side by side can match
    let desired = egui::vec2(
        (galley.size().x + icon_w + gap + pad.x * 2.0).max(ui.spacing().interact_size.x),
        galley.size().y.max(icon_w) + pad.y * 2.0,
    );
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    let hovered = resp.hovered() && enabled;
    let bg = if !enabled {
        fill
    } else if hovered {
        crate::theme::BG_CARD_HI()
    } else {
        fill
    };
    ui.painter().rect_filled(rect, egui::Rounding::same(crate::theme::R_INNER), bg);
    if false {
        ui.painter()
            .rect_stroke(rect, egui::Rounding::same(crate::theme::R_INNER), Stroke::new(1.0_f32, tint));
    }
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + pad.x + icon_w * 0.5, rect.center().y),
        Vec2::splat(icon_w),
    );
    draw(ui.painter(), icon_rect, icon, text_col, 0.85);
    if !label.is_empty() {
        let text_pos = egui::pos2(icon_rect.right() + gap, rect.center().y - galley.size().y * 0.5);
        ui.painter().galley(text_pos, galley, text_col);
    }
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, label, None);
    resp
}

/// A round icon-only button.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, tint: Color32, size: f32, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter().rect_filled(
            rect,
            egui::Rounding::same(size * 0.3),
            crate::theme::BG_CARD_HI(),
        );
    }
    let inner = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.56));
    draw(ui.painter(), inner, icon, if hovered { tint } else { tint.gamma_multiply(0.85) }, 0.9);
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, tip, None);
    resp.on_hover_text(tip)
}

/// An agent's face: one of the bird heads in `faces.rs`, in its colour.
/// The same seed and colour always give the same face.
pub fn draw_avatar(painter: &Painter, rect: Rect, seed: u64, palette_index: usize) {
    if !painter.clip_rect().intersects(rect) {
        return;
    }
    if crate::home::face_3d(painter, rect, seed, palette_index, false) {
        return;
    }
    crate::faces::draw(painter, rect, seed as usize, palette_index, crate::faces::Pose::default());
}

