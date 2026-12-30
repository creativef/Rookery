// Rookery — the first-run welcome.
//
// The house's text panel: which engines this Mac already has, the
// ready-made flock, and one button that moves all three in and opens their
// first room. Beside it the empty house fills as they arrive. Keys, other
// providers and the full builder are a quiet link away, for later.

use egui::{RichText, Sense, Vec2};

use crate::engines::auth::{AuthState, EngineKind};
use crate::model::{App, Tab_};
use crate::theme::*;
use crate::widgets::*;

/// What the person chose on the welcome sheet.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    /// Make Quill, Lark and Wren and open #first-roost.
    Flock,
    /// Open the builder for an agent of their own.
    Own,
    /// Go to Settings > Providers (keys, other services).
    Providers,
    /// Close the sheet and look around.
    Look,
}

/// The welcome in the house's text panel: what this Mac has, the three
/// birds ready to move in, and one button. The house beside it stands
/// empty, and fills as they arrive.
pub fn panel(ui: &mut egui::Ui, app: &mut App) {
    let mut choice: Option<Choice> = None;
    ui.label(RichText::new("Welcome to Rookery").color(CREAM()).size(crate::theme::ts(30.0)).family(crate::theme::strong_family()));
    ui.add(egui::Label::new(RichText::new("A house of AI agents that work side by side on your Mac. Three birds are ready to move in.").color(FOG()).size(crate::theme::ts(16.0))).wrap());
    ui.add_space(14.0);
    let foot = crate::theme::ts(15.0) * 4.0 + 50.0;
    egui::ScrollArea::vertical()
        .drag_to_scroll(false)
        .id_salt("onboard_scroll")
        .max_height((ui.available_height() - foot).max(120.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            crate::widgets::follow_focus(ui);
            flock(ui);
            ui.add_space(14.0);
            engines_line(ui, app);
        });
    ui.add_space(10.0);
    footer(ui, &mut choice);

    if let Some(c) = choice {
        app.onboarded = true;
        app.onboard_step = 0;
        app.auth_routed = true;
        app.tab = Tab_::Agents;
        match c {
            Choice::Flock => crate::creator::make_flock_and_room(app),
            Choice::Own => {
                crate::creator::open_draft(app);
                app.say("Say in a sentence what it should do");
            }
            Choice::Providers => {
                app.tab = Tab_::Settings;
                app.settings_section = crate::settings::PROVIDERS;
            }
            Choice::Look => app.say("Welcome aboard"),
        }
    }
}

/// The empty house, lights off, and the three birds moving in one by one,
/// each to the room its job suggests.
pub fn scene(ui: &mut egui::Ui, app: &App) {
    let view = ui.max_rect();
    let (_, resp) = ui.allocate_exact_size(view.size(), Sense::hover());
    let now = ui.input(|i| i.time) as f32;
    let start_id = egui::Id::new("welcome_started");
    let started: f32 = ui.ctx().data_mut(|d| *d.get_temp_mut_or_insert_with(start_id, || now));
    let since = now - started;
    // all in at once where motion is calm; otherwise one every second or so
    let arrived = if app.calm_now() { crate::creator::FLOCK.len() } else { ((since - 0.6) / 1.1).floor().clamp(0.0, crate::creator::FLOCK.len() as f32 + 0.0) as usize };
    let mut used: Vec<usize> = Vec::new();
    let rs: Vec<crate::house::Resident> = crate::creator::FLOCK
        .iter()
        .take(arrived)
        .enumerate()
        .map(|(k, (name, shape, colour, job))| {
            let mut place = crate::house::guess_place(job, k);
            while used.contains(&place) {
                place = (place + 1) % crate::house::PLACES.len();
            }
            used.push(place);
            crate::house::Resident {
                name: name.to_string(),
                kind: crate::birds::Kind::of(*shape as u64),
                plum: crate::birds::plumage(*colour),
                seed: *shape as u64,
                palette: *colour,
                place,
                act: crate::birds::Act::Idle,
                done: None,
                id: k as f32 * 0.9,
                paused: false,
                life: Default::default(),
            }
        })
        .collect();
    let words = if rs.is_empty() { "An empty house, waiting for its first birds".to_string() } else { format!("{} moved in", rs.iter().map(|r| r.name.clone()).collect::<Vec<_>>().join(", ")) };
    crate::widgets::named(ui, &resp, egui::WidgetType::Label, &words, None);
    let mut c = crate::canvas::Canvas::new();
    crate::house::home(&mut c, view, view.height(), &crate::house::HomeScene { residents: &rs, min_rooms: 6, t: since, nq: app.house.eve, sel: None, letter: None, shift: None, visible: ui.clip_rect(), weather: crate::home::sky_now(app) });
    crate::home::paint(&ui.painter_at(view), c);
    if !app.calm_now() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(if arrived < crate::creator::FLOCK.len() { 50 } else { 500 }));
    }
}

/// The engines this Mac already has, in plain words, with a sign-in link
/// only where one is needed. Keys and other services wait in Settings.
fn engines_line(ui: &mut egui::Ui, app: &mut App) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
        for k in EngineKind::ALL {
            let state = app.auth_state(k);
            let (word, tint) = match &state {
                AuthState::SignedIn(_) => ("ready", LAUREL()),
                AuthState::Unknown | AuthState::Checking => ("checking\u{2026}", FOG()),
                AuthState::NotInstalled => ("not on this Mac", FOG()),
                AuthState::SignedOut => ("needs a sign-in", AMBER()),
                AuthState::Failed(_) => ("couldn't check", AMBER()),
            };
            // a pill is laid out whole: start a new line when it won't fit
            let words = format!("{}: {word}", k.display());
            let need = ui.fonts(|f| f.layout_no_wrap(words.clone(), egui::FontId::proportional(crate::theme::ts(12.0)), CREAM()).size().x) + 24.0;
            if ui.available_size_before_wrap().x < need && ui.cursor().left() > ui.max_rect().left() + 1.0 {
                ui.end_row();
            }
            pill_frame(tint).fill(crate::theme::tinted(tint, 18)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.5, tint);
                    ui.label(RichText::new(format!("{}: {word}", k.display())).color(CREAM()).size(crate::theme::ts(12.0)))
                        .on_hover_text(format!("{} on this Mac", k.display()));
                });
            });
            if matches!(state, AuthState::SignedOut) && link(ui, &format!("sign in to {}", k.company())).clicked() {
                app.start_sign_in(k, false);
            }
        }
    });
    if app.connected_count() == 0 {
        ui.add_space(4.0);
        ui.add(egui::Label::new(
            RichText::new("You can make the flock now; they start working once Claude or Codex is ready.")
                .color(FOG())
                .size(crate::theme::ts(11.5)),
        ).wrap());
    }
}

/// The three ready-made birds, one to a row: face, name, kind and job.
fn flock(ui: &mut egui::Ui) {
    for (name, shape, colour, job) in crate::creator::FLOCK {
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
            crate::faces::draw(ui.painter(), r, shape, colour, crate::faces::Pose::default());
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let kind = format!("a {} {}", crate::faces::COLORS[colour].0.to_lowercase(), crate::faces::SHAPES[shape].to_lowercase());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).color(CREAM()).size(crate::theme::ts(16.0)).family(crate::theme::strong_family()));
                    ui.label(RichText::new(kind).color(FOG()).size(crate::theme::ts(14.0)));
                });
                ui.add(egui::Label::new(RichText::new(job).color(CREAM()).size(crate::theme::ts(14.0))).wrap());
            });
        });
        ui.add_space(10.0);
    }
}

/// The one way forward, and the quiet alternatives.
fn footer(ui: &mut egui::Ui, choice: &mut Option<Choice>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        // each choice moves to the next line whole, never split mid-phrase
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        if crate::creator::primary_button(ui, "Move them in", true).on_hover_text("Makes Quill, Lark and Wren and opens their first room").clicked() {
            *choice = Some(Choice::Flock);
        }
        if link(ui, "make my own").clicked() {
            *choice = Some(Choice::Own);
        }
        if link(ui, "other providers").on_hover_text("OpenRouter, DeepSeek, a model on this Mac, or your own service").clicked() {
            *choice = Some(Choice::Providers);
        }
        // in the same flow, so at large text it wraps instead of overlapping
        if quiet(ui, "look around first").clicked() {
            *choice = Some(Choice::Look);
        }
    });
}
