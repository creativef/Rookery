// Rookery — how big things are. Two separate controls:
//   Interface size: everything (text, buttons, spacing) grows together.
//   Text size: only the words, for reading comfort.
// Both live in Settings > Appearance and in the "Aa" button in the top bar.

use crate::model::App;
use crate::theme::*;
use egui::{RichText, Vec2};

pub const ZOOM_MIN: f32 = 0.75;
pub const ZOOM_MAX: f32 = 2.0;
pub const TEXT_MIN: u32 = 85;
pub const TEXT_MAX: u32 = 140;

/// The smallest window (in Mac points) at an interface size: the usual
/// 980 x 640 of room for the app, grown with the zoom so a larger interface
/// still fits. On a screen too small for that, the screen is the limit and
/// the layout copes with the room it gets.
pub fn min_window(zoom: f32) -> Vec2 {
    Vec2::new(980.0, 640.0) * zoom.max(1.0)
}

/// Keep the window's minimum size in step with the interface size.
pub fn keep_min_window(ctx: &egui::Context, zoom: f32) {
    let key = egui::Id::new("rookery_min_window_zoom");
    if ctx.data(|d| d.get_temp::<f32>(key)) == Some(zoom) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(key, zoom));
    let mut min = min_window(zoom);
    if let Some(screen) = ctx.input(|i| i.viewport().monitor_size) {
        min = min.min(screen - Vec2::new(0.0, 60.0));
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(min));
}

pub fn zoom_by(app: &mut App, step: f32) {
    app.zoom = (((app.zoom + step) * 20.0).round() / 20.0).clamp(ZOOM_MIN, ZOOM_MAX);
}

pub fn text_by(app: &mut App, step: i32) {
    app.text_size = (app.text_size as i32 + step).clamp(TEXT_MIN as i32, TEXT_MAX as i32) as u32;
}

/// Cmd + (or Cmd =), Cmd - and Cmd 0 change the interface size.
pub fn keys(ctx: &egui::Context, app: &mut App) {
    use egui::gui_zoom::kb_shortcuts as k;
    if ctx.input_mut(|i| i.consume_shortcut(&k::ZOOM_RESET)) {
        app.zoom = 1.0;
        app.text_size = 100;
    }
    if ctx.input_mut(|i| i.consume_shortcut(&k::ZOOM_IN) || i.consume_shortcut(&k::ZOOM_IN_SECONDARY)) {
        zoom_by(app, 0.1);
    }
    if ctx.input_mut(|i| i.consume_shortcut(&k::ZOOM_OUT)) {
        zoom_by(app, -0.1);
    }
}

/// A row of  [ - ]  value  [ + ]  with the value in the middle.
pub fn stepper(ui: &mut egui::Ui, label: &str, value: String, can_down: bool, can_up: bool) -> i32 {
    let mut out = 0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let b = |ui: &mut egui::Ui, t: &str, on: bool, name: String| {
            let r = ui.add_enabled(
                on,
                egui::Button::new(RichText::new(t).size(ts(16.0)).color(CREAM()))
                    .min_size(Vec2::new(34.0, 30.0))
                    .rounding(R_INNER),
            );
            crate::widgets::named(ui, &r, egui::WidgetType::Button, &name, None);
            r.clicked()
        };
        if b(ui, "-", can_down, format!("Smaller {label}")) {
            out = -1;
        }
        ui.add_sized(Vec2::new(58.0, 30.0), egui::Label::new(RichText::new(value).color(CREAM()).size(ts(14.0))));
        if b(ui, "+", can_up, format!("Bigger {label}")) {
            out = 1;
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_step_and_stay_in_range() {
        let mut app = App::demo();
        app.zoom = 1.0;
        for _ in 0..30 {
            zoom_by(&mut app, 0.1);
        }
        assert_eq!(app.zoom, ZOOM_MAX);
        for _ in 0..30 {
            zoom_by(&mut app, -0.1);
        }
        assert_eq!(app.zoom, ZOOM_MIN);
        app.text_size = 100;
        text_by(&mut app, 5);
        assert_eq!(app.text_size, 105);
        for _ in 0..20 {
            text_by(&mut app, 5);
        }
        assert_eq!(app.text_size, TEXT_MAX);
    }

    /// The real thing: Cmd + makes egui draw bigger, and the setting is kept.
    #[test]
    fn cmd_plus_really_zooms_the_interface() {
        let ctx = egui::Context::default();
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut app = App::demo();
        app.zoom = 1.0;
        let frame = |ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>| {
            let input = egui::RawInput { events, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                keys(ctx, app);
                if (ctx.zoom_factor() - app.zoom).abs() > 0.001 {
                    ctx.set_zoom_factor(app.zoom);
                }
            });
        };
        let cmd_plus = egui::Event::Key {
            key: egui::Key::Equals,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        frame(&ctx, &mut app, vec![cmd_plus]);
        frame(&ctx, &mut app, vec![]);
        assert!((app.zoom - 1.1).abs() < 0.001);
        assert!((ctx.zoom_factor() - 1.1).abs() < 0.001, "egui zoom is {}", ctx.zoom_factor());
    }
}
