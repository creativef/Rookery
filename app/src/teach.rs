// Rookery — empty pages that teach by example.
//
// A fresh page shows what will be here (a faint preview drawn with the real
// shapes), why it's worth having, and one way to start. Used by Rooms,
// Usage, Schedule, Workflows and Work before they have anything to show.

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};

use crate::icons::Icon;
use crate::model::{App, Tab_};
use crate::theme::*;
use crate::widgets::*;

/// The card: an icon, a title, why it matters, a preview, then the actions.
pub fn card(ui: &mut Ui, icon: Icon, tint: Color32, title: &str, why: &str, preview: impl FnOnce(&mut Ui), actions: impl FnOnce(&mut Ui)) {
    card_frame(BG_CARD()).inner_margin(egui::Margin::same(18.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
            tile_at(ui, r, icon, tint);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(RichText::new(title).color(CREAM()).size(ts(17.0)).family(strong_family()).strong());
                ui.add(egui::Label::new(RichText::new(why).color(FOG()).size(ts(12.5))).wrap());
            });
        });
        ui.add_space(14.0);
        preview(ui);
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(12.0, 8.0);
            actions(ui);
        });
    });
}

/// A strip of the given height to draw a preview in.
fn strip(ui: &mut Ui, h: f32) -> Rect {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    ui.painter().rect_filled(r, R_INNER, BG_PANEL());
    r
}

fn ghost() -> Color32 {
    let c = FOG();
    rgba(c.r(), c.g(), c.b(), 46)
}

/// Faces of the first three agents (or the ready-made flock).
fn faces(app: &App) -> Vec<(usize, usize, String)> {
    let mine: Vec<(usize, usize, String)> = app
        .agents
        .iter()
        .filter(|a| !a.archived)
        .take(3)
        .map(|a| (a.seed as usize % crate::faces::SHAPES.len(), a.palette, a.name.clone()))
        .collect();
    if !mine.is_empty() {
        return mine;
    }
    crate::creator::FLOCK.iter().map(|(n, s, c, _)| (*s, *c, n.to_string())).collect()
}

// ------------------------------------------------------------------ rooms

pub fn rooms(ui: &mut Ui, app: &mut App) {
    let birds = faces(app);
    card(
        ui,
        Icon::Room,
        IRIS(),
        "Rooms: agents working together",
        "Put a few agents in a room and give them one job. They answer in turn, build on each other, and keep notes on a shared board.",
        |ui| {
            let r = strip(ui, 120.0);
            let p = ui.painter();
            for (k, (shape, colour, name)) in birds.iter().enumerate() {
                let y = r.top() + 12.0 + k as f32 * 34.0;
                let x = r.left() + 14.0 + k as f32 * 18.0;
                let face = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(26.0));
                crate::faces::draw(p, face, *shape, *colour, crate::faces::Pose::default());
                let bubble = Rect::from_min_size(Pos2::new(face.right() + 8.0, y + 1.0), Vec2::new((r.width() * 0.55 - k as f32 * 30.0).max(120.0), 24.0));
                p.rect_filled(bubble, R_CARD, BG_CARD());
                p.text(Pos2::new(bubble.left() + 10.0, bubble.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(ts(11.5)), FOG());
                let line_x = bubble.left() + 16.0 + name.len() as f32 * 7.5;
                p.line_segment([Pos2::new(line_x, bubble.center().y), Pos2::new(bubble.right() - 12.0, bubble.center().y)], Stroke::new(5.0_f32, ghost()));
            }
        },
        |ui| {
            let has = app.agents.iter().any(|a| !a.archived);
            let label = if has { "Start a room with my agents" } else { "Make the flock and its room" };
            if crate::creator::primary_button(ui, label, true).clicked() {
                if has {
                    let ids: Vec<u64> = app.agents.iter().filter(|a| !a.archived).take(3).map(|a| a.id).collect();
                    if let Err(e) = app.new_room(crate::creator::FIRST_ROOM, "Your first room: everyone answers in turn.", ids) {
                        app.say(e);
                    }
                } else {
                    crate::creator::make_flock_and_room(app);
                }
            }
            if link(ui, "make one by hand").clicked() && app.room_form.is_none() {
                app.open_new_room();
            }
        },
    );
}

// ------------------------------------------------------------------ usage

pub fn usage(ui: &mut Ui, app: &mut App) {
    card(
        ui,
        Icon::Gauge,
        AMBER(),
        "What your agents use shows up here",
        "After the first run: spend per day, which agent and engine it went to, how much the cache saved, and when your agents are busiest.",
        |ui| {
            let r = strip(ui, 110.0);
            let p = ui.painter();
            let n = 18;
            let w = (r.width() - 28.0) / n as f32;
            for k in 0..n {
                let h = 14.0 + ((k * 37 + 11) % 60) as f32;
                let x = r.left() + 14.0 + k as f32 * w;
                let bar = Rect::from_min_max(Pos2::new(x + w * 0.2, r.bottom() - 12.0 - h), Pos2::new(x + w * 0.8, r.bottom() - 12.0));
                p.rect_filled(bar, R_BAR, ghost());
            }
        },
        |ui| {
            let has = app.agents.iter().any(|a| !a.archived);
            if crate::creator::primary_button(ui, if has { "Ask an agent something" } else { "Make the flock" }, true).clicked() {
                if has {
                    app.tab = Tab_::Agents;
                } else {
                    crate::creator::make_flock_and_room(app);
                }
            }
        },
    );
}

// ------------------------------------------------------------------ schedule

/// Ready-made routines: (button words, name, task, repeat, hour, the bird
/// it is meant for).
const ROUTINES: [(&str, &str, &str, crate::routines::Repeat, u8, &str); 2] = [
    (
        "Weekday mornings: a research digest",
        "Morning digest",
        "Give me a short digest of anything new worth knowing in my field this week, with sources.",
        crate::routines::Repeat::Weekdays,
        9,
        "Wren",
    ),
    (
        "Friday afternoons: the week's changelog",
        "Friday changelog",
        "Write this week's changelog from what changed in my folder, in plain words.",
        crate::routines::Repeat::Weekly(5),
        16,
        "Lark",
    ),
];

pub fn schedule(ui: &mut Ui, app: &mut App) {
    card(
        ui,
        Icon::Clock,
        LAUREL(),
        "Routines: work that starts on its own",
        "Pick a time and a task, and an agent starts it while Rookery is open. Start from one of these, then change anything.",
        |ui| {
            let r = strip(ui, 70.0);
            let p = ui.painter();
            let days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
            let w = (r.width() - 28.0) / 7.0;
            for (k, d) in days.iter().enumerate() {
                let x = r.left() + 14.0 + k as f32 * w + w / 2.0;
                p.text(Pos2::new(x, r.top() + 16.0), egui::Align2::CENTER_CENTER, d, egui::FontId::proportional(ts(11.0)), FOG());
                let on = k < 5;
                let c = if on { LAUREL() } else { ghost() };
                p.circle_filled(Pos2::new(x, r.top() + 42.0), 5.0, c);
                if k == 4 {
                    p.circle_stroke(Pos2::new(x, r.top() + 42.0), 9.0, Stroke::new(1.5_f32, CLAY()));
                }
            }
        },
        |ui| {
            let has = app.agents.iter().any(|a| !a.archived);
            for (label, name, task, repeat, hour, bird) in ROUTINES {
                if action(ui, Icon::Plus, label, AMBER(), has).clicked() {
                    let agent = app
                        .agents
                        .iter()
                        .find(|a| a.name == bird && !a.archived)
                        .or_else(|| app.agents.iter().find(|a| !a.archived))
                        .map(|a| a.id)
                        .unwrap_or(0);
                    app.seed_counter += 1;
                    let mut r = crate::model::Routine::blank(app.seed_counter, agent);
                    r.name = name.into();
                    r.task = task.into();
                    r.when = crate::routines::When { repeat, hour, minute: 0 };
                    // opens in the form, to check before it is saved
                    app.routine_form = Some(r);
                }
            }
            if !has {
                ui.label(RichText::new("Make an agent first; a routine needs someone to do it.").color(FOG()).size(ts(12.0)));
            }
        },
    );
}

// ------------------------------------------------------------------ workflows

pub fn workflows(ui: &mut Ui, app: &mut App) {
    card(
        ui,
        Icon::Spark,
        AMBER(),
        "Workflows: one hands over to the next",
        "Chain your agents: one drafts, a check decides, you approve, and the result lands where you want it.",
        |ui| {
            let r = strip(ui, 76.0);
            let p = ui.painter();
            let steps = [("Draft", AMBER()), ("Check", IRIS()), ("Approve", LAUREL()), ("Post", BLUE())];
            let w = (r.width() - 28.0) / steps.len() as f32;
            for (k, (name, c)) in steps.iter().enumerate() {
                let b = Rect::from_center_size(Pos2::new(r.left() + 14.0 + w * (k as f32 + 0.5), r.center().y), Vec2::new((w - 34.0).min(120.0), 34.0));
                p.rect(b, R_INNER, rgba(c.r(), c.g(), c.b(), 30), Stroke::new(1.0_f32, rgba(c.r(), c.g(), c.b(), 120)));
                p.text(b.center(), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(ts(12.0)), CREAM());
                if k + 1 < steps.len() {
                    let a = Pos2::new(b.right() + 4.0, b.center().y);
                    p.arrow(a, Vec2::new(w - b.width() - 10.0, 0.0), Stroke::new(1.2_f32, FOG()));
                }
            }
        },
        |ui| {
            if crate::creator::primary_button(ui, "Start from this one", true).clicked() {
                app.new_flow();
            }
            if crate::lessons_ui::soft_link(ui, "Or: write, review, approve").on_hover_text("One agent writes, another checks it against a checklist and sends back what fails, then you approve").clicked() {
                app.new_review_flow();
            }
        },
    );
}

// ------------------------------------------------------------------ work

pub fn work(ui: &mut Ui) {
    card(
        ui,
        Icon::Tray,
        AMBER(),
        "Work: everything in one place",
        "What your agents are doing, what's queued, and what waits on you, as cards you can drag from one agent to another. It fills up once you have agents.",
        |ui| {
            let r = strip(ui, 90.0);
            let p = ui.painter();
            let cols = ["Needs you", "Next", "Now", "Done today"];
            let w = (r.width() - 28.0) / cols.len() as f32;
            for (k, name) in cols.iter().enumerate() {
                let x = r.left() + 14.0 + k as f32 * w;
                p.text(Pos2::new(x + 6.0, r.top() + 14.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(ts(11.5)), if k == 0 { AMBER() } else { FOG() });
                for j in 0..(3 - k.min(2)) {
                    let c = Rect::from_min_size(Pos2::new(x + 4.0, r.top() + 28.0 + j as f32 * 18.0), Vec2::new(w - 12.0, 13.0));
                    p.rect_filled(c, R_BAR, ghost());
                }
            }
        },
        |_| {},
    );
}
