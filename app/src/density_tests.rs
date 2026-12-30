//! How much a screen shows: its texts by size and its controls. Nothing is
//! drawn below 14 pt at 100% text, and the busy screens stay calm.

use egui::accesskit::Action;
use egui::{Pos2, Rect, Shape, Vec2};

pub struct Count {
    pub texts: usize,
    pub under14: usize,
    pub small: usize,
    pub controls: usize,
    pub smallest: f32,
}

thread_local! { static TINY: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) }; }

fn walk(s: &Shape, screen: Rect, out: &mut Vec<f32>) {
    match s {
        Shape::Vec(v) => v.iter().for_each(|x| walk(x, screen, out)),
        Shape::Text(t) => {
            if !t.visual_bounding_rect().intersects(screen) || t.galley.text().trim().is_empty() {
                return;
            }
            for sec in &t.galley.job.sections {
                let txt = &t.galley.job.text[sec.byte_range.clone()];
                if txt.trim().is_empty() {
                    continue;
                }
                out.push(sec.format.font_id.size);
                if sec.format.font_id.size < 13.95 || (std::env::var("DENSITY_SMALL").is_ok() && sec.format.font_id.size < 15.5) {
                    TINY.with(|t| t.borrow_mut().push(format!("{:.1} {:?}", sec.format.font_id.size, txt.chars().take(30).collect::<String>())));
                }
            }
        }
        _ => {}
    }
}

pub fn count(view: &str) -> Count {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    crate::theme::allow_relayout(&ctx);
    crate::theme::apply(&ctx);
    ctx.enable_accesskit();
    let mut app = crate::model::App::demo();
    app.onboarded = true;
    crate::apply_view(&mut app, view);
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1190.0, 780.0));
    let mut o = None;
    for _ in 0..4 {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(screen);
        o = Some(ctx.run(input, |ctx| crate::shell::shell(ctx, &mut app)));
    }
    let o = o.unwrap();
    let mut sizes = Vec::new();
    for c in &o.shapes {
        walk(&c.shape, c.clip_rect.intersect(screen), &mut sizes);
    }
    let tree = o.platform_output.accesskit_update.expect("accesskit is on");
    let controls = tree.nodes.iter().filter(|(_, n)| n.supports_action(Action::Focus)).count();
    Count {
        texts: sizes.len(),
        under14: sizes.iter().filter(|s| **s < 13.95).count(),
        small: sizes.iter().filter(|s| **s < 15.5).count(),
        controls,
        smallest: sizes.iter().cloned().fold(f32::INFINITY, f32::min),
    }
}

/// Prints each busy screen's counts. Run by hand:
/// cargo test --release density -- --ignored --nocapture
#[test]
#[ignore]
fn print_density() {
    for v in ["agent", "house-room", "work", "nightshift-run", "nightshift-setup", "nightshift-report", "home", "library", "settings", "builder-new"] {
        let c = count(v);
        let tiny = TINY.with(|t| std::mem::take(&mut *t.borrow_mut()));
        println!("{v:20} texts {:4}  small(<15.5) {:4}  under 14 {:3}  controls {:3}  smallest {:.1}", c.texts, c.small, c.under14, c.controls, c.smallest);
        if !tiny.is_empty() { println!("    {tiny:?}"); }
    }
}
