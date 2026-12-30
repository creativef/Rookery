// Rookery — settings: engines, local servers, this machine, and the look.

use egui::{Align, Color32, Layout, Rect, RichText, Stroke, Vec2};

use crate::icons::Icon;
use crate::engines::auth::{AuthState, EngineKind};
use crate::engines::keys::KeyProvider;
use crate::providers::Provider;
use crate::theme::*;
use crate::widgets::*;

/// The sections of Settings, in the order of the list on the left. The words
/// after each name are what the search box matches.
pub const SECTIONS: [(&str, Icon, &str); 7] = [
    ("General", Icon::Cog, "send enter return shortcut composer stand-ins scripted placeholder welcome tour spending limit budget cap daily dollars about me project facts shared notes every agent knows"),
    ("Appearance", Icon::Lumen, "theme light dark system mac colour color accent size zoom interface faces motion calm seasons snow winter december lights"),
    ("Notifications", Icon::Bell, "notify notification banner alert sound approval finished failed room mute"),
    ("Providers", Icon::Halo, "engines claude codex sign in out login anthropic openai openrouter deepseek key"),
    ("Keyboard", Icon::Quill, "shortcuts keys command palette"),
    ("This Mac", Icon::Local, "tools installed npx node path data folder online offline local diagnostics privacy what leaves safety copy snapshot undo keep backup restore export import move zip routines closed background helper launchagent"),
    ("Help", Icon::Help, "help"),
];

/// Index of the Help section.
pub const HELP: usize = 6;

/// Index of the Providers section.
pub const PROVIDERS: usize = 3;

pub fn screen(ui: &mut egui::Ui, app: &mut crate::model::App) {
    let sec = app.settings_section.min(SECTIONS.len() - 1);

    egui::CentralPanel::default()
        .frame(egui::Frame::none().inner_margin(egui::Margin { left: 14.0, right: 24.0, top: 14.0, bottom: 10.0 }))
        .show_inside(ui, |ui| {
            egui::ScrollArea::vertical().drag_to_scroll(false)
                .id_salt("settings_body")
                .auto_shrink([false, false])
                .show(ui, |ui| { crate::widgets::follow_focus(ui);
                    ui.set_max_width(720.0);
                    page_header(ui, SECTIONS[sec].0, blurb(sec));
                    ui.add_space(12.0);
                    match sec {
                        0 => general(ui, app),
                        1 => appearance(ui, app),
                        2 => notifications(ui, app),
                        3 => providers(ui, app),
                        4 => keyboard(ui, app),
                        5 => this_mac(ui, app),
                        _ => crate::help::page(ui, &app.settings_query),
                    }
                    ui.add_space(20.0);
                });
        });
}

fn blurb(sec: usize) -> &'static str {
    match sec {
        0 => "How Rookery behaves day to day.",
        1 => "Day or evening, and your size.",
        2 => "Which moments are worth a banner on your Mac.",
        3 => "Connect the engines your agents think with.",
        4 => "Everything you can do without the mouse.",
        5 => "What Rookery found on this Mac, where your things live, and what goes online.",
        _ => "Short answers, and what's new in this version.",
    }
}


/// A group of rows under a small heading, on one card.
fn group(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    // a serif heading and its rows straight on the surface: no box
    ui.label(RichText::new(title).color(CREAM()).size(crate::theme::ts(16.0)).family(crate::theme::strong_family()));
    ui.add_space(2.0);
    egui::Frame::none()
        .inner_margin(egui::Margin::symmetric(0.0, 2.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            body(ui);
        });
    ui.add_space(22.0);
}

/// One setting: a name and a plain sentence on the left, its control on the right.
fn row(ui: &mut egui::Ui, first: bool, title: &str, desc: &str, control_w: f32, control: impl FnOnce(&mut egui::Ui)) {
    if !first {
        let y = ui.cursor().top();
        let x = ui.max_rect().x_range();
        ui.painter().hline(x, y, Stroke::new(1.0_f32, BG_LINE()));
    }
    ui.add_space(12.0);
    // The control never takes more than its width (and never more than
    // half the row), and wraps inside it; when the words would be squeezed
    // below a readable width, the control goes under them instead. Nothing
    // can push the row past the page.
    let avail = ui.available_width();
    let cw = control_w.min(avail * 0.5);
    let words = |ui: &mut egui::Ui, w: f32| {
        ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.add(egui::Label::new(RichText::new(title).color(CREAM()).size(crate::theme::ts(14.0))).wrap());
            if !desc.is_empty() {
                ui.add(egui::Label::new(RichText::new(desc).color(FOG()).size(crate::theme::ts(12.5))).wrap());
            }
        });
    };
    if avail - cw - 16.0 < 260.0 {
        words(ui, avail);
        ui.add_space(6.0);
        ui.allocate_ui_with_layout(Vec2::new(avail, 0.0), Layout::left_to_right(Align::Center).with_main_wrap(true), |ui| {
            ui.set_max_width(avail);
            control(ui);
        });
    } else {
        ui.horizontal(|ui| {
            words(ui, avail - cw - 16.0);
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 0.0), Layout::right_to_left(Align::Center).with_main_wrap(true), |ui| {
                ui.set_max_width(cw.max(ui.available_width()));
                control(ui);
            });
        });
    }
    ui.add_space(12.0);
}

/// A row whose control is a switch.
fn switch_row(ui: &mut egui::Ui, first: bool, title: &str, desc: &str, on: &mut bool) -> bool {
    let mut changed = false;
    row(ui, first, title, desc, 50.0, |ui| {
        changed = labelled_switch(ui, on, AMBER(), title).clicked();
    });
    changed
}

fn general(ui: &mut egui::Ui, app: &mut crate::model::App) {
    group(ui, "Writing to agents", |ui| {
        row(ui, true, "Send a message with", "The other key makes a new line.", 230.0, |ui| {
            let mut cmd = app.send_with_cmd;
            crate::creator::segmented_fixed(ui, &mut cmd, &[(true, "Cmd Enter"), (false, "Enter")], 220.0);
            app.send_with_cmd = cmd;
        });
    });
    group(ui, "Daily spending", |ui| {
        let o = app.overall_standing();
        let desc = format!(
            "One limit for every agent together, on top of each agent's own (set in Edit agent). Counts priced runs: Claude and OpenRouter. Codex reports tokens, not dollars, so its own limit is in tokens. Today so far: {}.",
            o.measure.show(o.used)
        );
        row(ui, true, "All agents together", &desc, 300.0, |ui| {
            let mut on = app.overall_usd.is_some();
            let mut v = app.overall_usd.unwrap_or(20.0);
            let before = app.overall_usd;
            labelled_switch(ui, &mut on, AMBER(), "All agents together");
            ui.add_enabled_ui(on, |ui| {
                ui.add(egui::DragValue::new(&mut v).range(0.10..=10_000.0).speed(0.1).fixed_decimals(2).prefix("$ ").suffix(" a day"));
            });
            app.overall_usd = if on { Some(v) } else { None };
            if app.overall_usd != before {
                app.limits_changed();
            }
        });
    });
    group(ui, "When a job goes in circles", |ui| {
        switch_row(
            ui,
            true,
            "Pause it and ask me",
            "When a job keeps doing the same thing with the same result, goes back and forth, hits the same error, or goes quiet, it's paused with its work kept, and you choose: Continue, give it a hint, or Stop. A build, a download or waiting on you never counts.",
            &mut app.stuck.on,
        );
        const SENSE: [(crate::stuck::Sense, &str); 3] = [(crate::stuck::Sense::Patient, "Patient"), (crate::stuck::Sense::Normal, "Normal"), (crate::stuck::Sense::Quick, "Quick")];
        let control_w = crate::creator::segmented_width(ui, &SENSE, 290.0) + 10.0;
        row(ui, false, "How soon", "Patient waits for 7 repeats or 40 quiet minutes; Normal 5 and 20; Quick 3 and 10.", control_w, |ui| {
            ui.add_enabled_ui(app.stuck.on, |ui| {
                let mut s = app.stuck.sense;
                crate::creator::segmented_fixed(ui, &mut s, &SENSE, 290.0);
                app.stuck.sense = s;
            });
        });
    });
    group(ui, "What every agent knows", |ui| {
        egui::Frame::none().inner_margin(egui::Margin { left: 18.0, right: 18.0, top: 14.0, bottom: 8.0 }).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add(egui::Label::new(RichText::new("Short notes every agent reads before its work, in its own chat and in rooms. Keep them to what's always true. No keys or passwords: they are taken out.").color(FOG()).size(crate::theme::ts(12.0))).wrap());
        ui.add_space(6.0);
        for (title, hint, field) in [
            ("About me", "Your name, what you do, how you like answers. \"I'm David. Short answers, plain words.\"", &mut app.about_me),
            ("Project facts", "What's true about the work. \"The shop runs on Shopify. Prices are in USD.\"", &mut app.project_facts),
        ] {
            ui.label(RichText::new(title).color(CREAM()).size(crate::theme::ts(13.0)).strong());
            let before = field.clone();
            crate::widgets::add_named_text(ui, egui::TextEdit::multiline(field).hint_text(hint).desired_rows(3).desired_width(f32::INFINITY), title);
            if field.chars().count() > crate::model::SHARED_NOTE_MAX {
                *field = field.chars().take(crate::model::SHARED_NOTE_MAX).collect();
            }
            if *field != before && crate::guard::has_secret(field) {
                *field = crate::guard::scrub(field).0;
            }
            ui.label(RichText::new(format!("{} of {} letters", field.chars().count(), crate::model::SHARED_NOTE_MAX)).color(DIM()).size(crate::theme::ts(10.5)));
            ui.add_space(6.0);
        }
        });
    });
    group(ui, "Agents' memory", |ui| {
        const EVERY: [(u32, &str); 4] = [(0, "Off"), (10, "10 turns"), (20, "20"), (40, "40")];
        let control_w = crate::creator::segmented_width(ui, &EVERY, 290.0) + 10.0;
        row(
            ui,
            true,
            "Review memory every",
            "After this many turns of an agent's own chat, a cheap model (Haiku for Claude, the most affordable for Codex) tidies its memory. You can undo each review from the chat.",
            control_w,
            |ui| {
                let mut every = app.review_every;
                crate::creator::segmented_fixed(ui, &mut every, &EVERY, 290.0);
                app.review_every = every;
            },
        );
        switch_row(
            ui,
            false,
            "Learn from my feedback",
            "When you mark an answer as not right and say why, or correct an agent in its chat, a cheap model turns your words (only yours) into one short lesson. Each agent's About page lists what it learned, to edit, pause or delete.",
            &mut app.learn.on,
        );
    });
    group(ui, "This app", |ui| {
        switch_row(
            ui,
            true,
            "Show scripted stand-in engines",
            "Stand-ins reply from a local script and talk to no service. Handy for trying Rookery out; off, only real engines appear.",
            &mut app.show_placeholders,
        );
        row(ui, false, "Welcome tour", "Run the first-start steps again: connect providers, then make an agent.", 120.0, |ui| {
            if action(ui, Icon::Play, "Start", AMBER(), true).clicked() {
                app.onboarded = false;
                app.onboard_step = 0;
            }
        });
    });
}

fn appearance(ui: &mut egui::Ui, app: &mut crate::model::App) {
    use crate::theme::Appearance;
    group(ui, "Theme", |ui| {
        ui.add_space(16.0);
        ui.horizontal_wrapped(|ui| {
            // the house paints itself: no own-colours editor any more
            for a in Appearance::ALL.into_iter().filter(|a| *a != Appearance::Custom) {
                if theme_tile(ui, a, app.appearance == a, &app.palette) && app.appearance != a {
                    app.appearance = a;
                }
                ui.add_space(8.0);
            }
        });
        if app.appearance == Appearance::Custom {
            ui.add_space(8.0);
            ui.label(RichText::new("Your own colours are saved, not used: the house has its own. For now it follows the Mac, light or dark; pick one above to change that.").color(FOG()).size(crate::theme::ts(14.0)));
        }
        ui.add_space(14.0);
    });
    group(ui, "Size", |ui| {
        row(ui, true, "Text size", "Only the words get bigger or smaller. Best for reading comfort.", 170.0, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                match crate::sizes::stepper(ui, "text", format!("{}%", app.text_size), app.text_size > crate::sizes::TEXT_MIN, app.text_size < crate::sizes::TEXT_MAX) {
                    -1 => crate::sizes::text_by(app, -5),
                    1 => crate::sizes::text_by(app, 5),
                    _ => {}
                }
            });
        });
        row(ui, false, "Interface size", "Everything grows or shrinks together: text, buttons and spacing. Cmd + and Cmd - work anywhere, Cmd 0 resets.", 170.0, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                match crate::sizes::stepper(ui, "interface", format!("{:.0}%", app.zoom * 100.0), app.zoom > crate::sizes::ZOOM_MIN + 0.001, app.zoom < crate::sizes::ZOOM_MAX - 0.001) {
                    -1 => crate::sizes::zoom_by(app, -0.1),
                    1 => crate::sizes::zoom_by(app, 0.1),
                    _ => {}
                }
            });
        });
    });
    // Accent colours are retired: the house has one set of colours, from
    // day to evening. The old choice stays saved.
    group(ui, "Motion and density", |ui| {
        // whether the 3D house is on, and if not, why: never a silent fallback
        let (state, says) = three_d_state(app.calm_now());
        row(ui, true, "3D house", &says, 130.0, |ui| {
            ui.label(egui::RichText::new(state).color(if state == "On" { crate::theme::LAUREL() } else { crate::theme::CORAL() }).strong());
        });
        switch_row(ui, false, "Seasons", "Blossom in spring, sunflowers in summer, turned leaves in autumn, snow in winter and lights on the roof in December, by your Mac's calendar.", &mut app.seasons);
        switch_row(ui, true, "Faces that move", "Agent faces blink and follow your pointer while you make or edit an agent.", &mut app.moving_faces);
        let why = if crate::theme::mac_reduces_motion() {
            "On while your Mac's Reduce Motion is on: spinners and fades slow right down, and the birds stand fully still."
        } else {
            "Spinners and fades slow right down. The birds hold their poses, breathing and blinking, and nothing flies or bounces. Also on whenever your Mac's Reduce Motion is."
        };
        switch_row(ui, false, "Calm motion", why, &mut app.calm);
    });
}

/// The 3D house's state in one word, and why, in one line.
pub fn three_d_state(calm: bool) -> (&'static str, String) {
    if crate::alive::usable() {
        let says = if calm {
            "The birds and rooms are drawn in 3D. Calm motion is on, so they hold their poses and only breathe and blink: turn it off to see them move about.".to_string()
        } else {
            "The birds and rooms are drawn in 3D, and move with what each agent is doing.".to_string()
        };
        ("On", says)
    } else {
        let says = match crate::alive::why_not() {
            Some(e) => format!("Off: your Mac's graphics refused it ({e}). The flat house is shown instead."),
            None => "Off: the flat house is shown.".to_string(),
        };
        ("Off", says)
    }
}

fn notifications(ui: &mut egui::Ui, app: &mut crate::model::App) {
    group(ui, "Tell me when", |ui| {
        switch_row(ui, true, "An agent needs my OK", "It hit an approval card and is waiting for Allow.", &mut app.notices.approvals);
        switch_row(ui, false, "A job finishes", "With the first line of the answer.", &mut app.notices.finished);
        switch_row(ui, false, "A job stops with an error", "So nothing fails quietly.", &mut app.notices.failed);
        switch_row(ui, false, "An agent answers in a room", "Replies in rooms, from you or from other agents.", &mut app.notices.rooms);
        switch_row(ui, false, "An agent nears or hits its daily limit", "At 80%, and when its queue is held.", &mut app.notices.limits);
    });
    group(ui, "How", |ui| {
        switch_row(ui, true, "Only while I'm in another app", "When Rookery is in front you can already see it.", &mut app.notices.only_away);
        switch_row(ui, false, "Play a sound", "The Glass sound, quietly.", &mut app.notices.sound);
        row(ui, false, "Try it", "Posts one now. The first time, macOS may ask whether Script Editor may show notifications: allow it, because that is how Rookery posts them.", 130.0, |ui| {
            if action(ui, Icon::Bell, "Send a test", AMBER(), true).clicked() {
                app.post_banner("Rookery".into(), "Notifications are on. Your agents will tap you on the shoulder here.");
            }
        });
    });
    ui.add(
        egui::Label::new(
            RichText::new("To silence one agent, right-click it in the list and choose Mute notices.")
                .color(FOG())
                .size(crate::theme::ts(12.5)),
        )
        .wrap(),
    );
}

/// A small drawn preview of a theme: a window with a sidebar and two lines.
fn theme_tile(ui: &mut egui::Ui, a: crate::theme::Appearance, on: bool, own: &crate::theme::Palette) -> bool {
    use crate::theme::Appearance;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(150.0, 128.0), egui::Sense::click());
    crate::widgets::named(ui, &resp, egui::WidgetType::RadioButton, &format!("{} theme", a.label()), Some(on));
    let p = ui.painter();
    let stroke = if on { Stroke::new(2.0_f32, AMBER()) } else if resp.hovered() { Stroke::new(1.0_f32, FOG()) } else { Stroke::new(1.0_f32, BG_LINE()) };
    let pic = Rect::from_min_size(r.min + Vec2::new(4.0, 4.0), Vec2::new(r.width() - 8.0, 86.0));
    // the previews are the house's own colours: Day and Evening
    let dark = ((11, 43, 41), (29, 81, 76), (253, 243, 220));
    let light = ((244, 248, 245), (234, 242, 236), (20, 48, 46));
    let tag = if a == crate::theme::Appearance::Custom { Color32::from_rgb(own.accent[0], own.accent[1], own.accent[2]) } else { crate::theme::accent_bright() };
    let paint = |rect: Rect, (bg, card, ink): ((u8, u8, u8), (u8, u8, u8), (u8, u8, u8))| {
        let c = |t: (u8, u8, u8)| Color32::from_rgb(t.0, t.1, t.2);
        p.rect_filled(rect, egui::Rounding::ZERO, c(bg));
        let side = Rect::from_min_size(rect.min + Vec2::new(6.0, 6.0), Vec2::new(26.0, rect.height() - 12.0));
        p.rect_filled(side, egui::Rounding::same(R_BAR), c(card));
        for k in 0..2 {
            let y = rect.top() + 14.0 + k as f32 * 12.0;
            let w = if k == 0 { 60.0 } else { 40.0 };
            p.rect_filled(Rect::from_min_size(egui::pos2(side.right() + 8.0, y), Vec2::new(w, 5.0)), egui::Rounding::same(2.0), c(ink));
        }
        p.rect_filled(
            Rect::from_min_size(egui::pos2(side.right() + 8.0, rect.bottom() - 18.0), Vec2::new(36.0, 9.0)),
            egui::Rounding::same(R_BAR),
            tag,
        );
    };
    let clip = p.with_clip_rect(pic);
    let _ = clip;
    let t = |x: [u8; 3]| (x[0], x[1], x[2]);
    match a {
        Appearance::Custom => paint(pic, (t(own.background), t(own.card), t(own.text))),
        Appearance::Clock => paint(pic, light),
        Appearance::Dark => paint(pic, dark),
        Appearance::Light => paint(pic, light),
        Appearance::System => {
            // half and half, split on the diagonal-free middle
            let (l, rr) = pic.split_left_right_at_fraction(0.5);
            paint(pic, light);
            let p2 = ui.painter().with_clip_rect(rr);
            let c = |t: (u8, u8, u8)| Color32::from_rgb(t.0, t.1, t.2);
            p2.rect_filled(rr, egui::Rounding::ZERO, c(dark.0));
            p2.rect_filled(Rect::from_min_size(egui::pos2(rr.left() + 6.0, rr.top() + 14.0), Vec2::new(50.0, 5.0)), egui::Rounding::same(2.0), c(dark.2));
            p2.rect_filled(Rect::from_min_size(egui::pos2(rr.left() + 6.0, rr.top() + 26.0), Vec2::new(30.0, 5.0)), egui::Rounding::same(2.0), c(dark.2));
            let _ = l;
        }
    }
    let p = ui.painter();
    p.rect_stroke(pic, egui::Rounding::same(R_INNER), stroke);
    p.text(
        egui::pos2(r.left() + 6.0, pic.bottom() + 14.0),
        egui::Align2::LEFT_CENTER,
        a.label(),
        crate::theme::text_font(13.0),
        if on { CREAM() } else { FOG() },
    );
    if on {
        p.circle_filled(egui::pos2(r.right() - 12.0, pic.bottom() + 14.0), 6.0, AMBER());
    }
    resp.clicked()
}

fn providers(ui: &mut egui::Ui, app: &mut crate::model::App) {
    ui.add(
        egui::Label::new(
            RichText::new("Sign in on each provider's own page. The sign-in stays with that provider's tool on this Mac; Rookery never sees your password.")
                .color(FOG())
                .size(crate::theme::ts(12.5)),
        )
        .wrap(),
    );
    ui.add_space(10.0);
    group(ui, "Sign in", |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.add_space(10.0);
        for kind in EngineKind::ALL {
            engine_card(ui, app, kind);
        }
        ui.add_space(10.0);
    });
    group(ui, "Your own providers", |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.add_space(10.0);
        own_providers(ui, app);
        ui.add_space(10.0);
    });
    group(ui, "API keys", |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.add_space(10.0);
        for kind in KeyProvider::ALL {
            key_card(ui, app, kind);
        }
        ui.add_space(10.0);
    });
    if app.show_placeholders {
        group(ui, "Scripted stand-ins", |ui| {
            for (n, p) in Provider::ALL.into_iter().filter(|p| !p.is_real()).enumerate() {
                let info = p.info();
                let used = app.agents.iter().filter(|a| a.provider == p).count();
                row(ui, n == 0, info.label, "Replies from a local script. Talks to no service.", 110.0, |ui| {
                    if used > 0 {
                        chip(ui, None, &format!("{} agent(s)", used), info.tint);
                    }
                });
            }
        });
    }
}

/// Providers the person adds: models on this Mac (Ollama, LM Studio, found
/// automatically) and any hosted service with an Anthropic-compatible API.
fn own_providers(ui: &mut egui::Ui, app: &mut crate::model::App) {
    use crate::catalog::{Listing, PRESETS};
    use crate::providers::Provider;
    app.probe_local(false);
    ui.add(
        egui::Label::new(
            RichText::new("Run agents on models on this Mac, or on any service that speaks Anthropic's API. Claude Code does the work, so it must be installed; it doesn't need a Claude sign-in for these.")
                .color(FOG())
                .size(crate::theme::ts(12.5)),
        )
        .wrap(),
    );
    ui.add_space(4.0);

    // the ones already added
    let mut remove = None;
    let mut check = None;
    for c in app.custom_providers.clone() {
        let listing = app.models_for(Provider::Custom, c.id);
        egui::Frame::none().fill(BG_DEEP()).rounding(R_INNER).inner_margin(egui::Margin::symmetric(10.0, 8.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::hover());
                tile_at(ui, r, if c.local { Icon::Local } else { Icon::Custom }, LAUREL());
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new(format!("{} \u{00b7} {}", c.name, if c.local { "on this Mac" } else { "API key" })).color(CREAM()).size(crate::theme::ts(12.5)).strong());
                    let (line, tint) = match &listing {
                        Listing::Loading => ("Checking...".to_string(), FOG()),
                        Listing::Ready(v) => (format!("{} model{} \u{00b7} {}", v.len(), if v.len() == 1 { "" } else { "s" }, c.base_url), LAUREL()),
                        Listing::Failed(why) => (why.clone(), CORAL()),
                    };
                    ui.label(RichText::new(line).color(tint).size(crate::theme::ts(11.5)));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if quiet(ui, "remove").clicked() {
                        remove = Some(c.id);
                    }
                    if quiet(ui, "check again").clicked() {
                        check = Some(c.id);
                    }
                });
            });
        });
    }
    if let Some(id) = remove {
        let name = app.custom(id).map(|c| c.name.clone()).unwrap_or_default();
        app.remove_custom_provider(id);
        app.say(format!("{name} removed"));
    }
    if let Some(id) = check {
        app.refresh_models(Provider::Custom, id);
    }

    // local servers found on this Mac and not added yet
    for p in PRESETS.iter().filter(|p| p.local) {
        if app.custom_providers.iter().any(|c| c.base_url == p.base_url) {
            continue;
        }
        if let Some(Listing::Ready(v)) = app.probe(p.name).cloned() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Found {} on this Mac with {} model{}.", p.name, v.len(), if v.len() == 1 { "" } else { "s" })).color(LAUREL()).size(crate::theme::ts(12.5)));
                if action(ui, Icon::Plus, &format!("Add {}", p.name), LAUREL(), true).clicked() {
                    match app.add_custom_provider(p.name, p.base_url, true, "") {
                        Ok(_) => app.say(format!("{} added", p.name)),
                        Err(e) => app.say(e),
                    }
                }
            });
        }
    }

    ui.add_space(4.0);
    if !app.provider_form.open {
        ui.horizontal(|ui| {
            if action(ui, Icon::Plus, "Add a provider", AMBER(), true).clicked() {
                app.provider_form = crate::catalog::Form { open: true, ..Default::default() };
                let p = &PRESETS[0];
                app.provider_form.name = p.name.into();
                app.provider_form.base_url = p.base_url.into();
            }
            if quiet(ui, "look on this Mac again").clicked() {
                app.probe_local(true);
            }
        });
        return;
    }

    // the add form
    egui::Frame::none().fill(BG_DEEP()).rounding(R_INNER).inner_margin(egui::Margin::symmetric(12.0, 10.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal_wrapped(|ui| {
            for (i, p) in PRESETS.iter().enumerate() {
                if chip_click(ui, Some(if p.local { Icon::Local } else { Icon::Custom }), p.name, AMBER(), app.provider_form.preset == i) {
                    let f = &mut app.provider_form;
                    f.preset = i;
                    f.name = if p.base_url.is_empty() { String::new() } else { p.name.into() };
                    f.base_url = p.base_url.into();
                    f.error.clear();
                }
            }
        });
        let preset = &PRESETS[app.provider_form.preset.min(PRESETS.len() - 1)];
        ui.add(egui::Label::new(RichText::new(preset.note).color(FOG()).size(crate::theme::ts(12.0))).wrap());
        let field_w = ui.available_width() - 90.0;
        let line = |ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str, secret: bool| {
            ui.horizontal(|ui| {
                ui.add_sized([80.0, 20.0], egui::Label::new(RichText::new(label).color(FOG()).size(crate::theme::ts(12.5))));
                crate::widgets::add_named_text(ui, egui::TextEdit::singleline(value).hint_text(hint).password(secret).desired_width(field_w), label);
            });
        };
        let f = &mut app.provider_form;
        line(ui, "Name", &mut f.name, "What you'll see in menus", false);
        line(ui, "Address", &mut f.base_url, "https://api.example.com/anthropic", false);
        let local = f.base_url.starts_with("http://localhost") || f.base_url.starts_with("http://127.0.0.1");
        line(ui, "API key", &mut f.key, if local { "Not needed on this Mac (unless you turned on a token)" } else { "Goes to the Keychain" }, true);
        if !f.error.is_empty() {
            ui.label(RichText::new(&f.error).color(CORAL()).size(crate::theme::ts(12.5)));
        }
        ui.horizontal(|ui| {
            if action(ui, Icon::Check, "Add and check", AMBER(), true).clicked() {
                let (name, url, key) = (app.provider_form.name.clone(), app.provider_form.base_url.clone(), std::mem::take(&mut app.provider_form.key));
                match app.add_custom_provider(&name, &url, local, &key) {
                    Ok(_) => {
                        app.say(format!("{name} added. Its models show in the agent builder."));
                        app.provider_form = Default::default();
                    }
                    Err(e) => app.provider_form.error = e,
                }
            }
            if quiet(ui, "cancel").clicked() {
                app.provider_form = Default::default();
            }
        });
    });
}

fn keyboard(ui: &mut egui::Ui, app: &crate::model::App) {
    let (send, line) = if app.send_with_cmd { ("Cmd Enter", "Enter") } else { ("Enter", "Shift Enter") };
    group(ui, "Shortcuts", |ui| {
        let keys = [
            ("Command palette", "Find any agent, page or action.", "Cmd K"),
            ("Switch pages", "1 Home, 2 Rooms, 3 Work, 4 Library, 5 Schedule, 6 Workflows, 7 Costs, 8 Settings.", "Cmd 1\u{2013}8"),
            ("New agent", "Opens the agent builder.", "Cmd N"),
            ("Create the agent", "In the agent builder.", "Cmd Enter"),
            ("Send a message", "In an agent's composer. Change it in General.", send),
            ("New line", "In an agent's composer.", line),
            ("Bigger or smaller", "The whole interface.", "Cmd + / Cmd -"),
            ("Close a dialog", "", "Esc"),
        ];
        for (n, (t, d, k)) in keys.iter().enumerate() {
            row(ui, n == 0, t, d, 130.0, |ui| {
                keycap(ui, k);
            });
        }
    });
}

/// A key name drawn as a small key.
fn keycap(ui: &mut egui::Ui, text: &str) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), crate::theme::text_font(12.5), CREAM());
    let (r, _) = ui.allocate_exact_size(galley.size() + Vec2::new(16.0, 10.0), egui::Sense::hover());
    ui.painter().rect(r, egui::Rounding::same(R_INNER), BG_DEEP(), Stroke::new(1.0_f32, BG_LINE()));
    ui.painter().hline(r.x_range().shrink(3.0), r.bottom() - 1.0, Stroke::new(1.0_f32, BG_LINE()));
    ui.painter().galley(r.center() - galley.size() / 2.0, galley, CREAM());
}

/// Rookery doctor: everything a run needs, one line each, with the fix.
fn checkup(ui: &mut egui::Ui, app: &mut crate::model::App) {
    use crate::doctor::{Fix, Level};
    let live = !crate::demo_only();
    let mut run: Option<bool> = None;
    group(ui, "Check this Mac", |ui| {
        let desc = "Engines and sign-ins, saved keys, how this app is signed, agents' tools, Node, disk and your data folder. Reading the saved keys may make macOS ask for your OK. The same check runs in Terminal as: rookery doctor";
        row(ui, true, "Rookery doctor", desc, 170.0, |ui| {
            if action(ui, Icon::Check, if app.doctor.is_some() { "Check again" } else { "Run the check" }, AMBER(), true).clicked() {
                run = Some(true);
            }
        });
        let Some(checks) = app.doctor.clone() else { return };
        let w = crate::doctor::worst(&checks);
        ui.add(egui::Label::new(RichText::new(crate::doctor::summary(w, true)).color(if w == Level::Fail { CORAL() } else if w == Level::Warn { EMBER() } else { crate::theme::legible(LAUREL()) }).size(crate::theme::ts(13.0))).wrap());
        ui.add_space(8.0);
        // problems first, then what's fine
        let mut sorted = checks.clone();
        sorted.sort_by(|a, b| b.level.cmp(&a.level));
        for c in &sorted {
            let (word, tint) = match c.level {
                Level::Fail => ("Fix", CORAL()),
                Level::Warn => ("Check", EMBER()),
                Level::Note => ("Note", FOG()),
                Level::Ok => ("OK", crate::theme::legible(LAUREL())),
            };
            ui.horizontal_top(|ui| {
                ui.add_sized(Vec2::new(44.0, 18.0), egui::Label::new(RichText::new(word).color(tint).size(crate::theme::ts(12.0)).strong()));
                ui.add_sized(Vec2::new(80.0, 18.0), egui::Label::new(RichText::new(c.area).color(DIM()).size(crate::theme::ts(12.0))));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add(egui::Label::new(RichText::new(&c.line).color(CREAM()).size(crate::theme::ts(13.0))).wrap());
                    if c.level >= Level::Warn && !c.step.is_empty() {
                        ui.add(egui::Label::new(RichText::new(&c.step).color(FOG()).size(crate::theme::ts(12.5))).wrap());
                        match c.fix {
                            Fix::Providers => {
                                if crate::widgets::quiet(ui, "Open Providers").clicked() {
                                    app.settings_section = PROVIDERS;
                                }
                            }
                            Fix::AskKeychain => {
                                if crate::widgets::quiet(ui, "Ask again").clicked() {
                                    run = Some(true);
                                }
                            }
                            Fix::None => {}
                        }
                    }
                });
            });
            ui.add_space(8.0);
        }
    });
    if let Some(keys) = run {
        let facts = app.gather_facts(keys && live);
        app.doctor = Some(crate::doctor::judge(&facts));
    }
}

/// A program on the PATH Rookery runs with (it borrows the login shell's PATH at start).
fn on_path(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
}

fn data_folder() -> std::path::PathBuf {
    crate::persist::data_dir()
}

/// Routines while the app is closed: a launchd entry the person turns on.
fn background(ui: &mut egui::Ui, app: &mut crate::model::App) {
    let live = !crate::demo_only();
    let dir = crate::helper::launch_agents_dir();
    let mut on = app.bg_routines;
    let desc = "Routines run on time even when Rookery is closed. A small macOS helper (a LaunchAgent) checks once a minute; it does nothing while Rookery is open. Turning this off removes it.";
    row(ui, false, "Routines while Rookery is closed", desc, 50.0, |ui| {
        ui.add_enabled_ui(live, |ui| {
            if labelled_switch(ui, &mut on, AMBER(), "Routines while Rookery is closed").clicked() {
                let exe = std::env::current_exe().unwrap_or_default();
                let log = crate::persist::data_dir().join("helper.log");
                let done = if on { crate::helper::install(&dir, crate::helper::LABEL, &exe, &[], &log) } else { crate::helper::uninstall(&dir, crate::helper::LABEL) };
                match done {
                    Ok(()) => {
                        app.bg_routines = on;
                        let _ = crate::persist::save(app);
                        app.say(if on { "Routines now run while Rookery is closed" } else { "Routines run only while Rookery is open" });
                    }
                    Err(e) => app.say(e),
                }
            }
        });
    });
    if live && app.bg_routines && !crate::helper::installed(&dir, crate::helper::LABEL) {
        ui.label(RichText::new("The helper's entry is missing: turn this off and on again.").color(CORAL()).size(crate::theme::ts(11.5)));
    }
}

/// Backups, restore and moving the workspace (backup.rs).
#[derive(Clone, Default)]
struct BackupUi {
    /// A backup or an imported workspace, waiting on a yes.
    picked: Option<(std::path::PathBuf, crate::backup::Preview, bool)>,
}

thread_local! {
    static BACKUP_UI: std::cell::RefCell<BackupUi> = std::cell::RefCell::new(BackupUi::default());
}

pub(crate) fn backups(ui: &mut egui::Ui, app: &mut crate::model::App) {
    let data = crate::persist::data_dir();
    let live = !crate::demo_only();
    let mut st = BACKUP_UI.with(|b| b.borrow().clone());
    // the title with its one button beside it
    ui.horizontal(|ui| {
        ui.label(RichText::new("Backups").color(CREAM()).size(crate::theme::ts(26.0)).family(crate::theme::strong_family()));
        crate::widgets::help_dot(ui, "Rookery also makes one before an update changes how your workspace is saved, and keeps that one for good. API keys stay in the Keychain and never go in a backup.");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if action(ui, Icon::Archive, "Back up now", AMBER(), live).clicked() {
                let _ = crate::persist::save(app);
                app.say(match crate::backup::now(&data, "manual") {
                    Some(_) => "Backed up".to_string(),
                    None => "Nothing saved yet to back up".to_string(),
                });
            }
        });
    });
    ui.add(egui::Label::new(RichText::new("A copy of your workspace every day, and one before each update. The newest 14 are kept.").color(FOG()).size(crate::theme::ts(15.0))).wrap());
    ui.add_space(14.0);
    // the list: one row each, in columns that share the page's width
    let list: Vec<(Option<std::path::PathBuf>, crate::backup::Preview)> = if live {
        crate::backup::list(&data).into_iter().take(crate::backup::KEEP).filter_map(|p| crate::backup::preview(&p).map(|pv| (Some(p), pv))).collect()
    } else {
        demo_backups(app)
    };
    if list.is_empty() {
        ui.label(RichText::new("None yet: the first one is made with today's first save.").color(FOG()).size(crate::theme::ts(12.5)));
    } else {
        // columns at fixed shares of the page: each cell wraps inside its
        // own column, all start on one line, and the row is as tall as its
        // tallest cell
        let x0 = ui.cursor().left();
        let w = ui.available_width();
        let cols = [(0.0, w * 0.26), (w * 0.26, w * 0.2), (w * 0.46, w * 0.36)];
        let line = |ui: &mut egui::Ui, cells: [RichText; 3], button: &mut dyn FnMut(&mut egui::Ui)| {
            let top = ui.cursor().top();
            let pad = 6.0;
            let mut bottom = top;
            for (k, text) in cells.into_iter().enumerate() {
                let (x, cw) = cols[k];
                let r = egui::Rect::from_min_size(egui::pos2(x0 + x, top + pad), Vec2::new(cw - 14.0, 400.0));
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min)));
                c.add(egui::Label::new(text).wrap());
                bottom = bottom.max(c.min_rect().bottom());
            }
            let r = egui::Rect::from_min_max(egui::pos2(x0 + w * 0.82, top + 3.0), egui::pos2(x0 + w, top + 400.0));
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(Layout::right_to_left(Align::Min)));
            button(&mut c);
            bottom = bottom.max(c.min_rect().bottom());
            ui.allocate_rect(egui::Rect::from_min_max(egui::pos2(x0, top), egui::pos2(x0 + w, bottom + pad)), egui::Sense::hover());
        };
        line(ui, ["When", "Why", "What it holds"].map(|h| RichText::new(h).color(DIM()).size(crate::theme::ts(12.5))), &mut |_| {});
        for (path, pv) in &list {
            let y = ui.cursor().top();
            ui.painter().hline(x0..=x0 + w, y, Stroke::new(1.0_f32, BG_LINE()));
            let on = st.picked.as_ref().is_some_and(|(q, x, _)| Some(q) == path.as_ref() || (path.is_none() && x.label == pv.label));
            {
                let holds = format!(
                    "{} agent{} \u{b7} {} room{} \u{b7} {} message{} \u{b7} {}",
                    pv.agents,
                    if pv.agents == 1 { "" } else { "s" },
                    pv.rooms,
                    if pv.rooms == 1 { "" } else { "s" },
                    pv.messages,
                    if pv.messages == 1 { "" } else { "s" },
                    size_words(pv.bytes)
                );
                let cells = [
                    RichText::new(&pv.when).color(CREAM()).size(crate::theme::ts(13.5)),
                    RichText::new(&pv.why).color(FOG()).size(crate::theme::ts(13.5)),
                    RichText::new(holds).color(FOG()).size(crate::theme::ts(13.5)),
                ];
                let mut clicked = false;
                line(ui, cells, &mut |ui: &mut egui::Ui| {
                    let r = ui.add(egui::Button::new(RichText::new(if on { "Shown below" } else { "Look inside" }).color(CREAM()).size(crate::theme::ts(13.0))).fill(crate::theme::wash(if crate::theme::is_dark() { 16 } else { 12 })).stroke(Stroke::NONE));
                    clicked = r.clicked();
                });
                if clicked {
                    st.picked = Some((path.clone().unwrap_or_default(), pv.clone(), false));
                }
            }
        }
    }
    ui.add_space(14.0);
    // moving: words first, then the two buttons, the same width, side by side
    ui.label(RichText::new("Move to another Mac").color(CREAM()).size(crate::theme::ts(14.0)));
    ui.add(egui::Label::new(RichText::new("Export makes a zip in Downloads: your workspace and room files, never keys. Import shows what a zip holds first.").color(FOG()).size(crate::theme::ts(12.5))).wrap());
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        let gal = |t: &str| ui.fonts(|f| f.layout_no_wrap(t.to_string(), egui::FontId::proportional(crate::theme::ts(13.0)), CREAM()).size().x);
        let bw = gal("Export workspace").max(gal("Import workspace\u{2026}")) + 15.0 + 6.0 + 20.0;
        ui.spacing_mut().interact_size.x = bw;
        if action(ui, Icon::Download, "Export workspace", AMBER(), live).clicked() {
            let _ = crate::persist::save(app);
            let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
            let t = crate::routines::local(crate::routines::now());
            let zip = home.join("Downloads").join(format!("Rookery workspace {}-{:02}-{:02}.zip", t.year + 1900, t.mon + 1, t.mday));
            app.say(match crate::backup::export(&data, &zip) {
                Ok(said) => format!("{said}: Downloads"),
                Err(e) => e,
            });
        }
        if action(ui, Icon::Upload, "Import workspace\u{2026}", AMBER(), live).clicked() {
            if let Some(zip) = rfd::FileDialog::new().set_title("Import a Rookery workspace").add_filter("Zip", &["zip"]).pick_file() {
                match crate::backup::unpack(&zip).and_then(|state| crate::backup::preview(&state).map(|pv| (state, pv)).ok_or_else(|| "That workspace can't be read".to_string())) {
                    Ok((state, mut pv)) => {
                        pv.label = format!("the workspace in {}", zip.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                        st.picked = Some((state, pv, true));
                    }
                    Err(e) => app.say(e),
                }
            }
        }
    });
    ui.add_space(8.0);
    if !live {
        ui.label(RichText::new("Backups, restore and export are off in try mode: nothing here touches your saved workspace.").color(FOG()).size(crate::theme::ts(11.5)));
    }
    // the preview, and the yes
    if let Some((path, pv, imported)) = st.picked.clone() {
        let busy = !app.runs.is_empty();
        crate::widgets::needs_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(format!("Restore {}?", pv.label)).color(CREAM()).size(crate::theme::ts(13.5)).strong());
            ui.label(RichText::new(format!(
                "It holds {} agent{}, {} room{}, {} message{} and {} routine{}. Your workspace now is backed up first, so this can be undone the same way.",
                pv.agents, if pv.agents == 1 { "" } else { "s" },
                pv.rooms, if pv.rooms == 1 { "" } else { "s" },
                pv.messages, if pv.messages == 1 { "" } else { "s" },
                pv.routines, if pv.routines == 1 { "" } else { "s" }
            )).color(FOG()).size(crate::theme::ts(12.0)));
            if busy {
                ui.label(RichText::new("Agents are working: stop them first, so nothing is lost mid-answer.").color(CORAL()).size(crate::theme::ts(12.0)));
            }
            ui.horizontal(|ui| {
                if action(ui, Icon::Restore, if imported { "Yes, import it" } else { "Yes, restore it" }, AMBER(), !busy && live).clicked() {
                    let _ = crate::persist::save(app);
                    match crate::backup::install(&data, &path) {
                        Ok(()) => {
                            crate::persist::load(app);
                            app.say(if imported { "Workspace imported; the one before is in Backups" } else { "Backup restored; the workspace before is in Backups" });
                        }
                        Err(e) => app.say(e),
                    }
                    st.picked = None;
                }
                if quiet(ui, "cancel").clicked() {
                    st.picked = None;
                }
            });
        });
    }
    BACKUP_UI.with(|b| *b.borrow_mut() = st);
}

/// "506 KB", "1.2 MB".
fn size_words(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else {
        format!("{} KB", (bytes / 1000).max(1))
    }
}

/// Backups to show in try mode and pictures (none are read from disk there).
fn demo_backups(app: &crate::model::App) -> Vec<(Option<std::path::PathBuf>, crate::backup::Preview)> {
    let total = crate::backup::message_count_now(app);
    let agents = app.agents.len();
    let rooms = app.channels.len();
    ["state-2026-12-24", "state-2026-12-23", "state-2026-12-23-160900-before-format-change", "state-2026-12-22-091512-manual", "state-2026-12-21", "state-2026-12-20-183100-before-migration"]
        .iter()
        .enumerate()
        .map(|(k, stem)| {
            let (when, why) = crate::backup::when_why(stem);
            let label = format!("{when} ({})", why.to_lowercase());
            (None, crate::backup::Preview { label, when, why, agents, rooms, messages: total.saturating_sub(k * 3), routines: 3, bytes: 518_325 - k as u64 * 9_000 })
        })
        .collect()
}

fn this_mac(ui: &mut egui::Ui, app: &mut crate::model::App) {
    checkup(ui, app);
    group(ui, "Tools Rookery uses", |ui| {
        let tools = [
            ("claude", "Claude Code", "Runs Claude agents, and OpenRouter and DeepSeek agents."),
            ("codex", "Codex", "Runs Codex agents."),
            ("npx", "Node.js (npx)", "Starts the web browser agents can use."),
        ];
        for (n, (cmd, name, what)) in tools.iter().enumerate() {
            let found = on_path(cmd);
            row(ui, n == 0, name, what, 300.0, |ui| match &found {
                Some(p) => {
                    // a long path ends in "…" inside the row; the whole path on hover
                    let full = p.display().to_string();
                    let home = std::env::var("HOME").unwrap_or_default();
                    let shown = if !home.is_empty() && full.starts_with(&home) { format!("~{}", &full[home.len()..]) } else { full.clone() };
                    ui.set_max_width(300.0);
                    ui.add(egui::Label::new(RichText::new(shown).monospace().color(LAUREL()).size(crate::theme::ts(11.5))).truncate()).on_hover_text(full);
                }
                None => {
                    ui.label(RichText::new("not found").color(CORAL()).size(crate::theme::ts(12.5)));
                }
            });
        }
        ui.add_space(2.0);
        ui.add(egui::Label::new(RichText::new("Installed something just now? Quit and reopen Rookery so it sees it.").color(FOG()).size(crate::theme::ts(12.0))).wrap());
        ui.add_space(12.0);
    });
    group(ui, "Your data", |ui| {
        row(ui, true, "Rookery's folder", "Your agents, chats, queues and settings in one file, plus each agent's browser profile.", 150.0, |ui| {
            let cp = crate::icons::icon_button(ui, Icon::Copy, FOG(), 28.0, "Copy the folder's path");
            if cp.clicked() {
                crate::widgets::copy_noted(ui.ctx(), data_folder().display().to_string(), cp.rect.left_top());
            }
            if action(ui, Icon::Archive, "Show in Finder", AMBER(), true).clicked() {
                let dir = data_folder();
                let _ = std::fs::create_dir_all(&dir);
                #[cfg(target_os = "macos")]
                let _ = std::process::Command::new("open").arg(&dir).spawn();
                #[cfg(not(target_os = "macos"))]
                let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
            }
        });
        row(ui, false, "Backups", "A copy every day, and one before each version change. Restore, move to another Mac, or back up now.", 230.0, |ui| {
            if crate::widgets::quiet(ui, "Open Backups in Library").clicked() {
                app.tab = crate::model::Tab_::Library;
                crate::library::PAGE.with(|c| c.set(2));
            }
        });
        background(ui, app);
        row(ui, false, "Safety copies kept", "Before each run, a copy of the agent's folder, so the run can be undone. This many per agent; older ones go.", 230.0, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for n in crate::changes::KEEP_CHOICES {
                    let on = app.snapshot_keep == n;
                    if crate::widgets::chip_click(ui, None, &n.to_string(), if on { AMBER() } else { FOG() }, on) {
                        app.snapshot_keep = n;
                    }
                }
            });
        });
        row(ui, false, "Diagnostics file", "A privacy-safe copy of what the app knows, for sharing when something breaks.", 150.0, |ui| {
            if action(ui, Icon::Archive, "Write file", AMBER(), true).clicked() {
                app.show_diag = true;
            }
        });
    });
    group(ui, "What goes online", |ui| {
        let rows = [
            ("Agents, chats and settings", "stay on this Mac", LAUREL()),
            ("Files agents make", "the agent's own folder", LAUREL()),
            ("Messages you send an agent", "go to its engine's company to be answered", AMBER()),
            ("Sign-ins", "kept by each engine's own tool, never by Rookery", FOG()),
            ("OpenRouter and DeepSeek keys", "the macOS Keychain", LAUREL()),
        ];
        for (n, (k, v, c)) in rows.iter().enumerate() {
            row(ui, n == 0, k, "", 320.0, |ui| {
                ui.label(RichText::new(*v).color(*c).size(crate::theme::ts(12.5)));
            });
        }
    });
}

/// One real engine: whether it is installed and signed in, with Sign in and
/// Sign out buttons that use the provider's own sign-in page.
pub fn engine_card(ui: &mut egui::Ui, app: &mut crate::model::App, kind: EngineKind) {
    let provider = match kind {
        EngineKind::Claude => Provider::Claude,
        EngineKind::Codex => Provider::Codex,
    };
    let state = app.auth_state(kind);
    let signing_in = app.login.as_ref().map(|l| l.kind) == Some(kind);
    let used = app.agents.iter().filter(|a| a.provider == provider).count();

    // a plain row under a hairline, like the house's other lists; the mark
    // is a neutral disc with the tool's first letter, never a company logo
    let line_y = ui.cursor().top();
    ui.painter().hline(ui.max_rect().x_range(), line_y, egui::Stroke::new(1.0_f32, BG_LINE()));
    egui::Frame::none()
        .inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 12.0, bottom: 12.0 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 17.0, BG_CARD());
                let first = kind.display().chars().next().unwrap_or('?').to_string();
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, first, egui::FontId::new(crate::theme::ts(16.0), crate::theme::strong_family()), CREAM());
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        RichText::new(format!("{} \u{00b7} {}", kind.display(), kind.company()))
                            .color(CREAM())
                            .size(crate::theme::ts(16.0))
                            .family(crate::theme::strong_family()),
                    );
                    let (line, tint) = match &state {
                        AuthState::Unknown => ("Not checked yet".to_string(), DIM()),
                        AuthState::Checking => ("Checking\u{2026}".to_string(), FOG()),
                        AuthState::NotInstalled => ("Not installed on this Mac".to_string(), CORAL()),
                        AuthState::SignedOut => ("Signed out".to_string(), AMBER()),
                        AuthState::SignedIn(how) => (format!("Signed in \u{00b7} {how}"), LAUREL()),
                        AuthState::Failed(why) => (why.clone(), CORAL()),
                    };
                    let tint = if tint == DIM() { FOG() } else { legible(tint) };
                    ui.label(RichText::new(line).color(tint).size(crate::theme::ts(14.0)));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if used > 0 {
                        ui.label(RichText::new(if used == 1 { "1 agent uses it".to_string() } else { format!("{used} agents use it") }).color(FOG()).size(crate::theme::ts(14.0)));
                    }
                });
            });

            if signing_in {
                ui.add_space(4.0);
                sign_in_panel(ui, app, kind);
                return;
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| match &state {
                AuthState::NotInstalled => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "Rookery can't find the `{}` command on this Mac. {}Install it in Terminal, then check again:",
                                kind.program(),
                                if kind == EngineKind::Codex {
                                    "Codex inside the ChatGPT app doesn't count: Rookery needs the Codex command-line tool. "
                                } else {
                                    ""
                                }
                            ))
                            .color(FOG())
                            .size(crate::theme::ts(11.5)),
                        )
                        .wrap(),
                    );
                    ui.label(RichText::new(kind.install_hint()).monospace().color(FOG()).size(crate::theme::ts(11.0)));
                    if quiet(ui, "copy").clicked() {
                        ui.ctx().copy_text(kind.install_hint().to_string());
                        app.say("Install command copied");
                    }
                    if quiet(ui, "check again").clicked() {
                        app.refresh_auth_one(kind);
                    }
                }
                AuthState::SignedIn(_) => {
                    if quiet(ui, "sign out").clicked() {
                        app.sign_out(kind);
                    }
                    if quiet(ui, "check again").clicked() {
                        app.refresh_auth_one(kind);
                    }
                }
                AuthState::Checking => {}
                _ => {
                    if action(ui, Icon::Play, &format!("Sign in with {}", kind.company()), CREAM(), true).clicked() {
                        app.start_sign_in(kind, false);
                    }
                    if kind == EngineKind::Codex && quiet(ui, "use a code instead").clicked() {
                        app.start_sign_in(kind, true);
                    }
                    if quiet(ui, "check again").clicked() {
                        app.refresh_auth_one(kind);
                    }
                }
            });
        });
}

/// Shown while the provider's sign-in page is open in the browser.
fn sign_in_panel(ui: &mut egui::Ui, app: &mut crate::model::App, kind: EngineKind) {
    let (url, code) = match app.login.as_ref() {
        Some(l) => (l.url.clone(), l.code.clone()),
        None => return,
    };
    ui.label(
        RichText::new(format!(
            "Finish signing in on {}'s page in your browser. This card updates when you're done.",
            kind.company()
        ))
        .color(FOG())
        .size(crate::theme::ts(11.0)),
    );
    if let Some(code) = code {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Your one-time code:").color(DIM()).size(crate::theme::ts(11.0)));
            ui.label(RichText::new(&code).monospace().color(AMBER()).size(crate::theme::ts(14.0)).family(crate::theme::strong_family()).strong());
            if quiet(ui, "copy").clicked() {
                ui.ctx().copy_text(code.clone());
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        if let Some(u) = &url {
            if quiet(ui, "open the sign-in page again").clicked() {
                crate::engines::auth::open_in_browser(u);
            }
            if quiet(ui, "copy link").clicked() {
                ui.ctx().copy_text(u.clone());
            }
        }
        if quiet(ui, "cancel").clicked() {
            app.cancel_sign_in();
        }
    });
    if kind == EngineKind::Claude {
        ui.horizontal(|ui| {
            ui.label(RichText::new("If the page shows a code, paste it here:").color(DIM()).size(crate::theme::ts(11.0)));
            egui::Frame::none()
                .fill(BG_PANEL())
                .rounding(R_INNER)
                .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                .show(ui, |ui| {
                    ui.set_width(160.0);
                    crate::widgets::add_named_text(ui, 
                        egui::TextEdit::singleline(&mut app.login_code)
                            .password(true)
                            .desired_width(f32::INFINITY)
                            .frame(false), "Sign-in code");
                });
            if quiet(ui, "send").clicked() {
                app.send_sign_in_code();
            }
        });
    }
}

/// A provider connected with an API key: paste it once, it goes to the
/// Keychain, and the field empties. The key is never shown again.
pub fn key_card(ui: &mut egui::Ui, app: &mut crate::model::App, kind: KeyProvider) {
    let provider = match kind {
        KeyProvider::OpenRouter => Provider::OpenRouter,
        KeyProvider::DeepSeek => Provider::DeepSeek,
    };
    let info = provider.info();
    let saved = app.has_key(kind);
    let used = app.agents.iter().filter(|a| a.provider == provider).count();
    egui::Frame::none()
        .fill(BG_DEEP())
        .rounding(R_INNER)
        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::hover());
                tile_at(ui, r, info.icon, info.tint);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new(format!("{} \u{00b7} API key", kind.display())).color(CREAM()).size(crate::theme::ts(12.0)).strong());
                    let (line, tint) = if saved {
                        ("Key saved in the Keychain".to_string(), LAUREL())
                    } else {
                        ("No key yet".to_string(), AMBER())
                    };
                    ui.label(RichText::new(line).color(tint).size(crate::theme::ts(11.0)));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if used > 0 {
                        chip(ui, None, &format!("{} agent(s)", used), info.tint);
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let field = app.key_input.entry(kind).or_default();
                egui::Frame::none()
                    .fill(BG_PANEL())
                    .rounding(R_INNER)
                    .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                    .show(ui, |ui| {
                        ui.set_width(230.0);
                        crate::widgets::add_named_text(ui, 
                            egui::TextEdit::singleline(field)
                                .password(true)
                                .hint_text(if saved { "Paste a new key to replace it" } else { "Paste your API key" })
                                .desired_width(f32::INFINITY)
                                .frame(false), "API key");
                    });
                let typed = !app.key_input.get(&kind).map(|s| s.trim().is_empty()).unwrap_or(true);
                if action(ui, Icon::Check, "Save", info.tint, typed).clicked() && typed {
                    app.save_key(kind);
                }
                if quiet(ui, "get a key").clicked() {
                    crate::engines::auth::open_in_browser(kind.key_page());
                }
                if saved && quiet(ui, "remove").clicked() {
                    app.remove_key(kind);
                }
            });
            ui.add(
                egui::Label::new(
                    RichText::new("Runs through Claude Code, so Claude Code must be installed. Your key stays in the Keychain and goes only to this provider.")
                        .color(DIM())
                        .size(crate::theme::ts(11.0)),
                )
                .wrap(),
            );
        });
}
