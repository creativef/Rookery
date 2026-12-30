// Rookery — the agent builder.
//
// One sheet, no steps: a big live face you shape with colour and kind, a
// name, the job in your own words, and the engine. Everything else (folder,
// browser, the written instructions) waits under "More" with good defaults,
// so a new agent takes three choices and one button.

use egui::{Align, Color32, Layout, Rect, RichText, Sense, Stroke, Vec2};

use crate::faces;
use crate::icons::{draw, Icon};
use crate::model::{App, Draft, Permission, Reasoning, Tab_};
use crate::providers::Provider;
use crate::theme::*;
use crate::widgets::*;


/// Jobs to start from, each one sentence a person might actually say.
const STARTERS: [(&str, &str); 4] = [
    ("Review my pull requests", "Review my pull requests and flag anything risky before I merge."),
    ("Keep a changelog", "Keep a tidy changelog from my commits and post it to me every Friday."),
    ("Research with sources", "Research a question properly and give me the answer with sources."),
    ("Draft email replies", "Watch my inbox and draft replies in my voice. Ask before sending anything."),
];

/// The ready-made flock offered on first run: a name, a face (bird, colour)
/// and the job, in plain words. Each becomes a real agent on the first
/// engine that is ready; nothing runs until the person sends a message.
pub const FLOCK: [(&str, usize, usize, &str); 3] = [
    ("Quill", 1, 2, "Review my pull requests and flag anything risky before I merge."),
    ("Lark", 4, 0, "Keep a tidy changelog from my commits and post it to me every Friday."),
    ("Wren", 3, 4, "Research a question properly and give me the answer with sources."),
];

/// The first things worth asking each ready-made bird: each works in an
/// empty folder and gives a useful answer on the first try. Written here,
/// not by a model, so they cost nothing and never fail.
const FIRST_ASKS: [(&str, [&str; 2]); 3] = [
    ("Quill", [
        "What are the five riskiest kinds of change you'd flag in a pull request, and why?",
        "Write me a short checklist I can paste into every pull request.",
    ]),
    ("Lark", [
        "Show me what one of your changelog entries looks like, using a made-up week.",
        "What should a good commit message say? Give me three examples.",
    ]),
    ("Wren", [
        "Find three good sources on reviewing AI-written code, and sum them up.",
        "What's the clearest explanation of git rebase vs merge? Give sources.",
    ]),
];

/// What a new agent's empty chat offers to send with one click.
pub fn first_asks(app: &App, idx: usize) -> Vec<String> {
    let Some(a) = app.agents.get(idx) else { return Vec::new() };
    if let Some((_, asks)) = FIRST_ASKS.iter().find(|(n, _)| *n == a.name) {
        return asks.iter().map(|s| s.to_string()).collect();
    }
    vec![
        "In three lines: how will you help me, and what do you need from me first?".to_string(),
        "Look around your folder and tell me what you find.".to_string(),
    ]
}

/// The room the ready-made flock starts in, and its first message.
pub const FIRST_ROOM: &str = "first-roost";
pub const KICKOFF: &str = "Warm-up: Wren, find one good article on reviewing pull requests. Quill, pull three checks out of it. Lark, write them up as a short note I can keep.";

/// "Make all three and start": the flock, a room with all of them in it,
/// and that room on screen with its kickoff ready to send.
pub fn make_flock_and_room(app: &mut App) {
    let start = app.agents.len();
    for k in 0..FLOCK.len() {
        make_starter(app, k);
    }
    let ids: Vec<u64> = app.agents[start..].iter().map(|a| a.id).collect();
    app.selected = start;
    match app.new_room(FIRST_ROOM, "Your first room: Quill, Lark and Wren answer in turn.", ids) {
        Ok(_) => {
            app.tab = Tab_::Channels;
            app.say("Quill, Lark and Wren are in #first-roost. Send the warm-up to watch them work together.");
        }
        Err(_) => {
            app.tab = Tab_::Agents;
            app.say("Quill, Lark and Wren are in the roost. Send one a message to start.");
        }
    }
}

/// Make an agent for a part of a ready-made workflow: its own name, bird
/// and colour, on the first engine that's ready, asking first before any
/// change. Returns its id.
pub fn make_helper(app: &mut App, title: &str, job: &str) -> u64 {
    open_draft(app);
    let taken: Vec<String> = app.agents.iter().map(|a| a.name.to_lowercase()).collect();
    let mut name = title.to_string();
    let mut n = 2;
    while taken.contains(&name.to_lowercase()) {
        name = format!("{title} {n}");
        n += 1;
    }
    app.draft.name = name.clone();
    app.draft.handle = format!("@{}", slug(&name));
    app.draft.prompt = job.to_string();
    finish(app);
    app.draft.open = false;
    app.agents.last().map(|a| a.id).unwrap_or(0)
}

/// Make the agent a project was missing, on the first engine that's ready and
/// asking first, like every new agent. `told` is added to what each of them is
/// told. The page stays where it is, and so does an agent being written.
pub fn make_hire(app: &mut App, name: &str, job: &str, told: &str) -> u64 {
    let (tab, sel, inside, draft) = (app.tab, app.selected, app.house.in_agent, app.draft.clone());
    open_draft(app);
    let taken = |n: &str| app.agents.iter().any(|a| a.name.eq_ignore_ascii_case(n) || a.handle.trim_start_matches('@').eq_ignore_ascii_case(&slug(n)));
    let mut free = name.to_string();
    let mut n = 2;
    while taken(&free) {
        free = format!("{name} {n}");
        n += 1;
    }
    app.draft.handle = format!("@{}", slug(&free));
    app.draft.name = free;
    app.draft.prompt = job.to_string();
    if !told.is_empty() {
        app.draft.instructions = format!("{}\n\n{told}", written_instructions(&app.draft));
        app.draft.custom_instructions = true;
    }
    finish(app);
    let id = app.agents.last().map(|a| a.id).unwrap_or(0);
    app.draft = draft;
    app.tab = tab;
    app.selected = sel;
    app.house.in_agent = inside;
    id
}

/// The engine a new agent starts on, by name.
pub fn new_engine(app: &App) -> &'static str {
    first_ready_engine(app).label()
}

/// Make one of the ready-made agents, exactly as the sheet would.
pub fn make_starter(app: &mut App, k: usize) {
    let (name, shape, colour, job) = FLOCK[k % FLOCK.len()];
    open_draft(app);
    app.draft.name = name.to_string();
    app.draft.handle = format!("@{}", slug(name));
    app.draft.avatar_seed = shape as u64;
    app.draft.palette = colour;
    app.draft.prompt = job.to_string();
    finish(app);
    app.draft.open = false;
}

pub fn open_draft(app: &mut App) {
    let mut d = Draft::new();
    d.open = true;
    d.auto_compact = true;
    d.notify = true;
    d.browser_on = false;
    // Ask first is the default (PRODUCT.md): every change waits for a yes
    d.permission = Permission::Ask;
    d.palette = (app.seed_counter as usize * 5) % faces::COLORS.len();
    d.avatar_seed = app.seed_counter * 3 % faces::SHAPES.len() as u64;
    d.name = pick_name(app.seed_counter.wrapping_mul(2654435761));
    d.handle = format!("@{}", slug(&d.name));
    d.provider = first_ready_engine(app);
    d.model = default_model(d.provider);
    app.seed_counter += 1;
    app.draft = d;
}

/// "Edit agent" from the right-click menu: the same sheet, filled in.
pub fn edit_agent(app: &mut App, idx: usize) {
    edit_instructions(app, idx);
    app.draft.opened = [false, false, false, false];
}

/// The same sheet, opened at the written instructions.
pub fn edit_instructions(app: &mut App, idx: usize) {
    let a = &app.agents[idx];
    let mut d = Draft::new();
    d.open = true;
    d.name = a.name.clone();
    d.handle = a.handle.clone();
    d.role = a.role.clone();
    d.prompt = a.role.clone();
    d.instructions = a.instructions.clone();
    d.custom_instructions = true;
    d.provider = a.provider;
    d.reasoning = a.reasoning;
    d.avatar_seed = a.seed;
    d.palette = a.palette;
    d.outfit = a.outfit.clone();
    d.workspace = a.workspace.clone();
    d.auto_compact = a.auto_compact;
    d.notify = a.notify;
    d.browser_on = a.web;
    d.permission = a.permission;
    d.editing = Some(a.id);
    d.model = a.model.clone();
    d.backups = a.backups.clone();
    d.second_opinion = a.second_opinion.clone();
    // a job on a backup right now: the sheet shows the agent's own engine
    if let Some(h) = &a.on_backup {
        d.provider = h.provider;
        d.endpoint = h.endpoint;
        d.model = h.model.clone();
    }
    d.endpoint = a.endpoint;
    d.limit = a.limit;
    d.opened = [false, true, false, false];
    app.draft = d;
    app.selected = idx;
}

/// The engine a new agent should start on: the first one that's ready.
fn first_ready_engine(app: &App) -> Provider {
    use crate::engines::auth::EngineKind;
    use crate::engines::keys::KeyProvider;
    if app.auth_state(EngineKind::Claude).is_signed_in() {
        Provider::Claude
    } else if app.auth_state(EngineKind::Codex).is_signed_in() {
        Provider::Codex
    } else if app.has_key(KeyProvider::OpenRouter) {
        Provider::OpenRouter
    } else if app.has_key(KeyProvider::DeepSeek) {
        Provider::DeepSeek
    } else {
        Provider::Claude
    }
}

fn sheet(ui: &mut egui::Ui, app: &mut App) {
    let editing = app.draft.editing.is_some();
    ui.spacing_mut().item_spacing.y = 0.0;

    // ---- the title, then the name
    let title = if editing { format!("Edit {}", app.draft.name.trim()) } else { "New agent".to_string() };
    ui.label(RichText::new(title).color(CREAM()).size(crate::theme::ts(30.0)).family(crate::theme::strong_family()));
    ui.add_space(14.0);
    label_row(ui, "Name", true);
    ui.horizontal(|ui| {
        let old = app.draft.name.clone();
        let w = ui.available_width() - 48.0;
        field(ui, w, |ui| {
            crate::widgets::add_named_text(ui,
                egui::TextEdit::singleline(&mut app.draft.name)
                    .desired_width(f32::INFINITY)
                    .frame(false)
                    .char_limit(40)
                    .hint_text("Give it a name")
                    .font(text_font(16.0)), "Agent name")
        });
        if app.draft.name != old {
            resync_handle(app, &old);
        }
        ui.add_space(8.0);
        if square_button(ui, Icon::Spark, "Suggest a name").clicked() {
            let old = app.draft.name.clone();
            let t = ui.input(|i| (i.time * 1000.0) as u64);
            app.draft.name = pick_name(t.wrapping_mul(2654435761) ^ app.draft.avatar_seed);
            resync_handle(app, &old);
        }
    });
    ui.add_space(16.0);

    // ---- the job
    label_row(ui, "What should it help with?", false);
    let w = ui.available_width();
    field(ui, w, |ui| {
        crate::widgets::add_named_text(ui, 
            egui::TextEdit::multiline(&mut app.draft.prompt)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .frame(false)
                .hint_text("Plain words are best: the job, the tone, and anything it must never do.")
                .font(text_font(15.0)), "What should it help with?")
    });
    if app.draft.prompt.trim().is_empty() && !editing {
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for (short, full) in STARTERS {
                if starter_chip(ui, short).clicked() {
                    app.draft.prompt = full.to_string();
                }
            }
        });
    }
    ui.add_space(16.0);
    look_pickers(ui, app);
    ui.add_space(18.0);

    // ---- engine and what it may do: one line for a new agent whose engine
    // is ready; the full choices when editing, when asked, or when the
    // engine needs a sign-in or a key
    let (status, _) = engine_status(app, app.draft.provider, app.draft.endpoint);
    let short = !editing && !app.draft.opened[3] && (status == "ready" || status.starts_with("checking"));
    if short {
        let engine = engine_choices(app)
            .into_iter()
            .find(|(p, e, _)| *p == app.draft.provider && *e == app.draft.endpoint)
            .map(|c| c.2)
            .unwrap_or_else(|| app.draft.provider.label().to_string());
        let how = match app.draft.permission {
            Permission::Workspace => "works inside its own folder",
            Permission::Ask => "asks you before any change",
            Permission::Full => "acts freely",
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new(format!("Runs on {engine} ({status}) and {how}.")).color(FOG()).size(crate::theme::ts(12.5)));
            let l = link(ui, "change");
            crate::widgets::named(ui, &l, egui::WidgetType::Button, "Change the engine", None);
            if l.clicked() {
                app.draft.opened[3] = true;
            }
        });
        ui.add_space(14.0);
    } else {
        label_row(ui, "Engine", false);
        engine_row(ui, app);
        ui.add_space(16.0);

        label_row(ui, "What it may do on its own", false);
        let mut p = app.draft.permission;
        segmented(ui, &mut p, &[(Permission::Workspace, "Inside its folder"), (Permission::Ask, "Ask me first"), (Permission::Full, "Act freely")]);
        app.draft.permission = p;
        ui.add_space(6.0);
        ui.add(egui::Label::new(RichText::new(app.draft.permission.blurb()).color(FOG()).size(crate::theme::ts(12.5))).wrap());
        ui.add_space(14.0);
    }

    // ---- more
    let more = app.draft.opened[1];
    if disclosure(ui, more, if more { "Fewer options" } else { "More: folder, backup models, browser, daily limit, instructions" }).clicked() {
        app.draft.opened[1] = !more;
    }
    if more {
        ui.add_space(12.0);
        more_options(ui, app);
    }

}

/// Bird, colour and its place in the house: what the preview beside the
/// form shows, standing in its room.
fn look_pickers(ui: &mut egui::Ui, app: &mut App) {
    label_row(ui, "Bird", false);
    {
        let n = faces::SHAPES.len();
        let gap = 8.0;
        let d = ((ui.available_width() - gap * (n - 1) as f32) / n as f32).min(56.0);
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), d + 6.0), Sense::hover());
        for i in 0..n {
            let rect = Rect::from_min_size(egui::pos2(row.left() + i as f32 * (d + gap), row.top() + 4.0), Vec2::splat(d));
            let resp = ui.interact(rect, ui.id().with(("shape", i)), Sense::click());
            let on = app.draft.avatar_seed as usize % n == i;
            let lift = ui.ctx().animate_bool_with_time(ui.id().with(("lift", i)), resp.hovered(), 0.1);
            if on {
                ui.painter().rect_filled(rect.expand(2.0), egui::Rounding::same(R_CARD), BG_CARD_HI());
                ui.painter().rect_stroke(rect.expand(2.0), egui::Rounding::same(R_CARD), Stroke::new(2.0_f32, crate::theme::accent_bright()));
            }
            let face = rect.shrink(4.0).translate(Vec2::new(0.0, -3.0 * lift));
            crate::home::face(ui, face, i as u64, app.draft.palette, false);
            if resp.clicked() {
                app.draft.avatar_seed = i as u64;
            }
            let name = faces::SHAPES[i];
            resp.on_hover_text(name)
                .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, format!("Bird: {name}")));
        }
    }
    ui.add_space(14.0);
    label_row(ui, "Colour", false);
    {
        let n = faces::COLORS.len();
        let gap = 8.0;
        let d = ((ui.available_width() - gap * (n - 1) as f32) / n as f32).min(32.0);
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), d + 10.0), Sense::hover());
        for i in 0..n {
            let c = egui::pos2(row.left() + d / 2.0 + 4.0 + i as f32 * (d + gap), row.center().y);
            let rect = Rect::from_center_size(c, Vec2::splat(d + 6.0));
            let resp = ui.interact(rect, ui.id().with(("swatch", i)), Sense::click());
            let on = app.draft.palette % n == i;
            let rad = if resp.hovered() { d / 2.0 + 1.5 } else { d / 2.0 };
            ui.painter().circle_filled(c, rad, faces::color(i));
            if on {
                ui.painter().circle_stroke(c, d / 2.0 + 4.0, Stroke::new(2.5_f32, CREAM()));
            }
            if resp.clicked() {
                app.draft.palette = i;
            }
            let name = faces::COLORS[i].0;
            resp.on_hover_text(name)
                .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, format!("Colour {name}")));
        }
    }
    ui.add_space(14.0);
    label_row(ui, "What it wears", false);
    {
        let place = draft_place(app);
        let guess = crate::alive::outfit_for(place);
        let chosen = app.draft.outfit.as_deref().and_then(crate::alive::bird::Outfit::from_key);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            let mut pick = |ui: &mut egui::Ui, label: String, on: bool, key: Option<String>| {
                let resp = if on { crate::home::pill(ui, &label, CREAM(), BG_PANEL()) } else { crate::home::pill(ui, &label, BG_CARD_HI(), CREAM()) };
                crate::widgets::named(ui, &resp, egui::WidgetType::RadioButton, &format!("Wears: {label}"), Some(on));
                if resp.clicked() {
                    app.draft.outfit = key;
                }
            };
            pick(ui, format!("For its room ({})", guess.name().to_lowercase()), chosen.is_none(), None);
            for o in crate::alive::bird::Outfit::ALL {
                pick(ui, o.name().to_string(), chosen == Some(o), Some(o.key().to_string()));
            }
        });
    }
    ui.add_space(14.0);
    label_row(ui, "Its place in the house", false);
    let place = draft_place(app);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for (k, p) in crate::house::PLACES.iter().enumerate() {
            let on = k == place;
            let resp = if on { crate::home::pill(ui, p.1, CREAM(), BG_PANEL()) } else { crate::home::pill(ui, p.1, BG_CARD_HI(), CREAM()) };
            crate::widgets::named(ui, &resp, egui::WidgetType::RadioButton, &format!("Room: {}", p.1), Some(on));
            if resp.clicked() {
                app.draft.place = Some(p.0.to_string());
            }
        }
    });
}

/// The draft's room: the one picked, or the one its job suggests.
fn draft_place(app: &App) -> usize {
    let guessed = crate::house::guess_place(&app.draft.prompt, app.agents.len());
    app.draft.place.as_deref().and_then(crate::house::place_index).unwrap_or(guessed)
}

/// The new agent standing in its room, as it will move in: it follows
/// every pick on the left as it is made.
pub fn preview(ui: &mut egui::Ui, app: &App) {
    let r = ui.max_rect();
    let (_, resp) = ui.allocate_exact_size(r.size(), Sense::hover());
    let place = draft_place(app);
    let name = if app.draft.name.trim().is_empty() { "Your new agent".to_string() } else { app.draft.name.trim().to_string() };
    crate::widgets::named(ui, &resp, egui::WidgetType::Label, &format!("{name}, a {} {}, in the {}", faces::COLORS[app.draft.palette % faces::COLORS.len()].0.to_lowercase(), faces::SHAPES[app.draft.avatar_seed as usize % faces::SHAPES.len()].to_lowercase(), crate::house::PLACES[place].1.to_lowercase()), None);
    let who = crate::house::Resident {
        name,
        kind: crate::birds::Kind::of(app.draft.avatar_seed),
        plum: crate::birds::plumage(app.draft.palette),
        seed: app.draft.avatar_seed,
        palette: app.draft.palette,
        place,
        act: crate::birds::Act::Idle,
        done: None,
        id: 0.7,
        paused: false,
                life: Default::default(),
    };
    let mut c = crate::canvas::Canvas::new();
    let t = if app.calm_now() { 4.0 } else { ui.input(|i| i.time) as f32 };
    if crate::alive::usable() {
        // the new bird in 3D, in its room, as it will move in
        let qn = (app.house.eve * 14.0).round() / 14.0;
        let (w, h) = (r.width(), r.height());
        let sky = crate::canvas::layer("house-sky-3d", format!("{w}x{h}:{qn}"), r, |k| crate::house::sky_town(k, w, h, qn));
        c.shapes.extend(sky.iter().cloned());
        crate::home::paint(&ui.painter_at(r), c);
        let look = crate::alive::look_of(app.draft.avatar_seed, app.draft.palette, app.draft.outfit.as_deref(), place, &app.draft.role);
        // its own room alone, as it will be on its page
        let rooms = [crate::alive::world::RoomSpec { place, rug: look.c, lived: true }];
        let who = [crate::alive::Who { id: u64::MAX, look, pose: crate::alive::bird::Pose::Work, room: 0, name: String::new(), away: false, shelf: 0, tray: false, web: false, blind: false }];
        let input = crate::alive::In {
            key: "new",
            rooms: &rooms,
            sites: &[],
            who: &who,
            shot: crate::alive::Shot::Inside,
            eve: app.house.eve,
            season: Default::default(),
            t,
            dt: ui.input(|i| i.stable_dt).clamp(0.0, 0.1),
            still: app.calm_now(),
            gentle: crate::home::gentle_calm(app),
            pointer: ui.input(|i| i.pointer.hover_pos()),
            clicked: ui.input(|i| if i.pointer.primary_clicked() { i.pointer.interact_pos() } else { None }),
        };
        let clip = ui.clip_rect().intersect(r);
        crate::alive::show(ui, r, clip, &input);
        if !app.calm_now() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
        }
        return;
    }
    crate::house::agent_room(&mut c, r, &who, t, app.house.eve);
    crate::home::paint(&ui.painter_at(r), c);
    if !app.calm_now() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
}

/// The builder as a page in the house's text panel: the form, with Move in
/// (or Save) and Cancel pinned under it.
pub fn page(ui: &mut egui::Ui, app: &mut App) {
    let mut save = false;
    let mut close = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let foot = 64.0;
    egui::ScrollArea::vertical()
        .drag_to_scroll(false)
        .id_salt("builder_scroll")
        .max_height((ui.available_height() - foot).max(120.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            crate::widgets::follow_focus(ui);
            ui.set_width(ui.available_width() - 8.0);
            sheet(ui, app);
        });
    ui.add_space(12.0);
    sheet_actions(ui, app, &mut save, &mut close);
    if save {
        finish(app);
    } else if close {
        app.draft.open = false;
    }
}

/// Cancel and Create, pinned under the sheet so they never scroll away.
fn sheet_actions(ui: &mut egui::Ui, app: &mut App, save: &mut bool, close: &mut bool) {
    let editing = app.draft.editing.is_some();
    ui.horizontal(|ui| {
        let ready = !app.draft.name.trim().is_empty();
        let label = if editing { "Save changes" } else { "Move in" };
        let fill = if ready { crate::theme::accent_bright() } else { BG_CARD_HI() };
        let ink = if ready { crate::theme::on_accent() } else { FOG() };
        let b = crate::home::pill(ui, label, fill, ink).on_hover_text(if ready { "Cmd Enter" } else { "It needs a name" });
        if b.clicked() && ready {
            *save = true;
        }
        if crate::home::pill(ui, "Cancel", BG_CARD_HI(), CREAM()).clicked() {
            *close = true;
        }
    });
    if !app.draft.name.trim().is_empty() && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter)) {
        *save = true;
    }
}

fn more_options(ui: &mut egui::Ui, app: &mut App) {
    // right under the engine it backs up
    backups_editor(ui, app);
    ui.add_space(14.0);

    label_row(ui, "Second opinion", false);
    let mut so = app.draft.second_opinion.take();
    let me = app.draft.editing;
    crate::secondop::editor(ui, app, &mut so, Some(me.unwrap_or(u64::MAX)), &[], "agent");
    app.draft.second_opinion = so;
    ui.add_space(14.0);

    // first, so "Raise limit" lands on it
    label_row(ui, "Daily limit", false);
    crate::cap::limit_editor(ui, &mut app.draft.limit, app.draft.provider);
    ui.add_space(14.0);

    label_row(ui, "Folder", false);
    ui.horizontal(|ui| {
        let w = ui.available_width() - 104.0;
        let hint = format!("~/work/{}", slug(&app.draft.name));
        field(ui, w, |ui| {
            crate::widgets::add_named_text(ui, 
                egui::TextEdit::singleline(&mut app.draft.workspace)
                    .desired_width(f32::INFINITY)
                    .frame(false)
                    .hint_text(hint)
                    .font(text_font(14.0)), "Folder")
        });
        ui.add_space(8.0);
        if quiet(ui, "Choose...").clicked() {
            if let Some(dir) = rfd::FileDialog::new().set_title("Pick the agent's folder").pick_folder() {
                app.draft.workspace = dir.display().to_string();
            }
        }
    });
    ui.add_space(4.0);
    ui.label(RichText::new("It works in this folder.").color(FOG()).size(crate::theme::ts(12.5)));
    ui.add_space(14.0);

    switch_row(ui, "Its own web browser", "A Chrome window it drives and you can watch. Not at Ask me first.", &mut app.draft.browser_on);
    switch_row(ui, "Tell me when it finishes", "A Mac notification when a job is done or it needs you.", &mut app.draft.notify);
    switch_row(ui, "Summarise long threads", "The engine shortens a long conversation by itself.", &mut app.draft.auto_compact);
    if let Some(aid) = app.draft.editing {
        ui.add_space(4.0);
        crate::voice::picker(ui, &mut app.voice, crate::voice::For::Agent(aid));
    }
    ui.add_space(6.0);

    label_row(ui, "Instructions", false);
    if !app.draft.custom_instructions {
        app.draft.instructions = written_instructions(&app.draft);
    }
    let before = app.draft.instructions.clone();
    let w = ui.available_width();
    field(ui, w, |ui| {
        crate::widgets::add_named_text(ui, 
            egui::TextEdit::multiline(&mut app.draft.instructions)
                .desired_rows(6)
                .desired_width(f32::INFINITY)
                .frame(false)
                .font(text_font(13.5)), "Instructions")
    });
    if app.draft.instructions != before {
        app.draft.custom_instructions = true;
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(if app.draft.custom_instructions {
                "Yours. Rookery won't rewrite them."
            } else {
                "Written from the job above as you type. Edit them and they're yours."
            })
            .color(FOG())
            .size(crate::theme::ts(12.5)),
        );
        if app.draft.custom_instructions && app.draft.editing.is_none() && quiet(ui, "write them again").clicked() {
            app.draft.custom_instructions = false;
        }
    });
}

/// The models a job moves to when the agent's own can't run it, in order.
fn backups_editor(ui: &mut egui::Ui, app: &mut App) {
    label_row(ui, "Backup models", false);
    ui.label(
        RichText::new("When its model hits a limit, runs out of quota or won't run, the job moves to the first of these, then the next. A model that turns the request down stays turned down.")
            .color(FOG())
            .size(crate::theme::ts(12.5)),
    );
    ui.add_space(6.0);
    let choices = engine_choices(app);
    let mut remove: Option<usize> = None;
    let n = app.draft.backups.len();
    for k in 0..n {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}.", k + 1)).color(DIM()).size(crate::theme::ts(12.5)));
            let (p, ep) = (app.draft.backups[k].provider, app.draft.backups[k].endpoint);
            let mut picked: Option<(Provider, u64)> = None;
            let combo = egui::ComboBox::from_id_salt(("backup_engine", k))
                .selected_text(RichText::new(app.provider_name(p, ep)).size(crate::theme::ts(13.5)).color(CREAM()))
                .width(130.0)
                .show_ui(ui, |ui| {
                    for (cp, cid, label) in &choices {
                        let (word, col) = engine_status(app, *cp, *cid);
                        ui.horizontal(|ui| {
                            if ui.selectable_label(*cp == p && *cid == ep, RichText::new(label).size(crate::theme::ts(13.5))).clicked() {
                                picked = Some((*cp, *cid));
                            }
                            ui.label(RichText::new(word).color(col).size(crate::theme::ts(12.0)));
                        });
                    }
                });
            crate::widgets::name_only(ui, &combo.response, &format!("Backup {} provider", k + 1));
            if let Some((np, nid)) = picked {
                if (np, nid) != (p, ep) {
                    app.draft.backups[k] = crate::fallback::Backup { provider: np, endpoint: nid, model: default_model(np) };
                }
            }
            let (p, ep) = (app.draft.backups[k].provider, app.draft.backups[k].endpoint);
            let mut m = std::mem::take(&mut app.draft.backups[k].model);
            // the same width on every row, room left for "refresh" and Remove
            let w = (ui.available_width() - 150.0).max(120.0);
            model_picker(ui, app, p, ep, &mut m, &format!("backup_model_{k}"), w);
            app.draft.backups[k].model = m;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if quiet(ui, "Remove").clicked() {
                    remove = Some(k);
                }
            });
        });
    }
    if let Some(k) = remove {
        app.draft.backups.remove(k);
    }
    if app.draft.backups.len() < 3 && quiet(ui, if n == 0 { "Add a backup model" } else { "Add another" }).clicked() {
        // a different engine first: a limit on one provider rarely holds on another
        let p = engine_choices(app)
            .into_iter()
            .map(|c| (c.0, c.1))
            .find(|(cp, cid)| (*cp, *cid) != (app.draft.provider, app.draft.endpoint) && engine_status(app, *cp, *cid).0 == "ready")
            .unwrap_or((app.draft.provider, app.draft.endpoint));
        app.draft.backups.push(crate::fallback::Backup { provider: p.0, endpoint: p.1, model: default_model(p.0) });
    }
}

/// Is this engine ready to run: signed in, or holding a key?
pub fn engine_status(app: &App, p: Provider, endpoint: u64) -> (&'static str, Color32) {
    use crate::engines::auth::EngineKind;
    let ready = match p {
        Provider::Claude => app.auth_state(EngineKind::Claude).is_signed_in(),
        Provider::Codex => app.auth_state(EngineKind::Codex).is_signed_in(),
        Provider::Custom => app.custom(endpoint).and_then(|c| c.token()).is_some(),
        _ => p.key_provider().map(|k| app.has_key(k)).unwrap_or(true),
    };
    let checking = match p {
        Provider::Claude => !app.auth_state(EngineKind::Claude).is_settled(),
        Provider::Codex => !app.auth_state(EngineKind::Codex).is_settled(),
        _ => false,
    };
    if ready {
        ("ready", LAUREL())
    } else if checking {
        // still asking the CLI: don't say "not signed in" before we know
        ("checking\u{2026}", FOG())
    } else if p.key_provider().is_some() || p == Provider::Custom {
        ("needs a key", AMBER())
    } else {
        ("not signed in", AMBER())
    }
}

/// Every engine a new agent can use: the built-in ones, then the person's own.
pub fn engine_choices(app: &App) -> Vec<(Provider, u64, String)> {
    let mut v: Vec<(Provider, u64, String)> = Provider::ALL
        .into_iter()
        .filter(|p| *p != Provider::Custom && (p.is_real() || app.show_placeholders))
        .map(|p| (p, 0, p.label().to_string()))
        .collect();
    for c in &app.custom_providers {
        v.push((Provider::Custom, c.id, c.name.clone()));
    }
    v
}

/// The model a new agent starts with on this provider.
pub fn default_model(p: Provider) -> String {
    match p.key_provider() {
        Some(k) => k.default_model().to_string(),
        None => String::new(),
    }
}

fn engine_row(ui: &mut egui::Ui, app: &mut App) {
    let choices = engine_choices(app);
    let w = ui.available_width();
    egui::Frame::none()
        .fill(BG_DEEP())
        .stroke(Stroke::new(1.0_f32, BG_LINE()))
        .rounding(egui::Rounding::same(R_CARD))
        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
        .show(ui, |ui| {
            ui.set_width(w - 28.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            // 1. which provider
            ui.horizontal(|ui| {
                let (p, ep) = (app.draft.provider, app.draft.endpoint);
                ui.label(RichText::new("Provider").color(FOG()).size(crate::theme::ts(12.5)));
                ui.add_space(14.0);
                let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                draw(ui.painter(), r, p.icon(), crate::theme::ink(p.tint()), 0.9);
                let mut picked: Option<(Provider, u64)> = None;
                { let combo_shown = egui::ComboBox::from_id_salt("builder_engine")
                    .selected_text(RichText::new(app.provider_name(p, ep)).size(crate::theme::ts(15.0)).color(CREAM()))
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for (cp, cid, label) in &choices {
                            let (word, col) = engine_status(app, *cp, *cid);
                            ui.horizontal(|ui| {
                                if ui.selectable_label(*cp == p && *cid == ep, RichText::new(label).size(crate::theme::ts(14.0))).clicked() {
                                    picked = Some((*cp, *cid));
                                }
                                ui.label(RichText::new(word).color(col).size(crate::theme::ts(12.0)));
                            });
                        }
                        ui.separator();
                        if ui.selectable_label(false, RichText::new("Add a provider...").color(AMBER()).size(crate::theme::ts(13.5))).clicked() {
                            picked = Some((Provider::Custom, u64::MAX));
                        }
                    }); crate::widgets::name_only(ui, &combo_shown.response, "Engine"); combo_shown };
                match picked {
                    Some((_, u64::MAX)) => {
                        app.tab = crate::model::Tab_::Settings;
                        app.settings_section = crate::settings::PROVIDERS;
                        app.provider_form.open = true;
                        app.draft.open = false;
                    }
                    Some((np, nid)) if (np, nid) != (p, ep) => {
                        app.draft.provider = np;
                        app.draft.endpoint = nid;
                        app.draft.model = default_model(np);
                    }
                    _ => {}
                }
                let (word, col) = engine_status(app, app.draft.provider, app.draft.endpoint);
                ui.label(RichText::new(word).color(col).size(crate::theme::ts(12.5)));
            });
            // 2. which model
            ui.horizontal(|ui| {
                ui.label(RichText::new("Model").color(FOG()).size(crate::theme::ts(12.5)));
                ui.add_space(26.0);
                let (p, ep) = (app.draft.provider, app.draft.endpoint);
                let mut m = std::mem::take(&mut app.draft.model);
                model_picker(ui, app, p, ep, &mut m, "builder_model", 260.0);
                app.draft.model = m;
            });
            // 3. how hard it thinks
            ui.horizontal(|ui| {
                ui.label(RichText::new("Thinking").color(FOG()).size(crate::theme::ts(12.5)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut r = app.draft.reasoning;
                    segmented_small(ui, &mut r, &[(Reasoning::Deep, "Deep"), (Reasoning::Standard, "Standard"), (Reasoning::Brisk, "Brisk")]);
                    app.draft.reasoning = r;
                });
            });
        });
    let (word, _) = engine_status(app, app.draft.provider, app.draft.endpoint);
    if word != "ready" {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("You can make it now and connect the provider before it runs.").color(FOG()).size(crate::theme::ts(12.5)));
            if quiet(ui, "Connect").clicked() {
                app.tab = crate::model::Tab_::Settings;
                app.settings_section = crate::settings::PROVIDERS;
                app.draft.open = false;
            }
        });
    }
}

/// The models as a list to click, under a search box that has the focus,
/// so you can just start typing. Every model is there; the list scrolls.
pub fn model_list(ui: &mut egui::Ui, app: &mut App, list: &[crate::catalog::ModelChoice], model: &mut String) -> bool {
    let mut changed = false;
    let search = crate::widgets::add_named_text(ui, 
        egui::TextEdit::singleline(&mut app.model_search)
            .hint_text("Search models, like sonnet, kimi or llama")
            .desired_width(f32::INFINITY)
            .font(text_font(14.0)), "Search models");
    if !search.has_focus() && app.model_search.is_empty() {
        search.request_focus();
    }
    let q = app.model_search.trim().to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let hits: Vec<&crate::catalog::ModelChoice> = list
        .iter()
        .filter(|c| {
            let hay = format!("{} {}", c.label, c.id).to_lowercase();
            words.iter().all(|w| hay.contains(w))
        })
        .collect();
    ui.add_space(2.0);
    ui.label(
        RichText::new(if q.is_empty() {
            format!("{} models", list.len())
        } else {
            format!("{} of {} models", hits.len(), list.len())
        })
        .color(FOG())
        .size(crate::theme::ts(11.5)),
    );
    ui.add_space(2.0);
    // Enter picks the first match.
    if !hits.is_empty() && search.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        *model = hits[0].id.clone();
        changed = true;
    }
    let row_h = 26.0;
    egui::ScrollArea::vertical().drag_to_scroll(false).max_height(380.0).auto_shrink([false, true]).show_rows(ui, row_h, hits.len(), |ui, range| { crate::widgets::follow_focus(ui);
        for c in &hits[range] {
            let on = *model == c.id;
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
            if on {
                ui.painter().rect_filled(r, egui::Rounding::same(R_INNER), crate::theme::tinted(AMBER(), 40));
            } else if resp.hovered() {
                ui.painter().rect_filled(r, egui::Rounding::same(R_INNER), crate::theme::wash(14));
            }
            let label = if c.label.is_empty() { &c.id } else { &c.label };
            ui.painter().text(egui::pos2(r.left() + 8.0, r.center().y), egui::Align2::LEFT_CENTER, crate::truncate(label, 40), text_font(13.5), CREAM());
            if !c.id.is_empty() && c.id != *label {
                ui.painter().with_clip_rect(r).text(egui::pos2(r.right() - 8.0, r.center().y), egui::Align2::RIGHT_CENTER, crate::truncate(&c.id, 34), text_font(11.5), FOG());
            }
            crate::widgets::named(ui, &resp, egui::WidgetType::SelectableLabel, label, Some(on));
            if resp.clicked() {
                *model = c.id.clone();
                changed = true;
            }
        }
    });
    if hits.is_empty() {
        ui.label(RichText::new("No model matches that.").color(FOG()).size(crate::theme::ts(12.5)));
    }
    if changed {
        app.model_search.clear();
    }
    changed
}

/// Pick a model from what the provider offers right now, with a search box.
/// If the list can't be fetched, the model id can be typed instead.
pub fn model_picker(ui: &mut egui::Ui, app: &mut App, p: Provider, endpoint: u64, model: &mut String, salt: &str, width: f32) -> bool {
    use crate::catalog::Listing;
    let listing = app.models_for(p, endpoint);
    let mut changed = false;
    match listing {
        Listing::Ready(list) => {
            // A provider's own list: start on its first model when none is set.
            if model.trim().is_empty() && p == Provider::Custom {
                if let Some(first) = list.first() {
                    *model = first.id.clone();
                    changed = true;
                }
            }
            let current = list.iter().find(|c| c.id == *model).map(|c| c.label.clone()).unwrap_or_else(|| app.model_label(p, model));
            let current = if current.is_empty() { "Pick a model".to_string() } else { current };
            let button = egui::Button::new(RichText::new(crate::truncate(&current, 34)).size(crate::theme::ts(14.0)).color(CREAM()))
                .min_size(Vec2::new(width, 28.0))
                .fill(BG_CARD())
                .stroke(Stroke::new(1.0_f32, BG_LINE()));
            let resp = ui.add(button).on_hover_text("Choose a model. Type to search.");
            let pop = ui.make_persistent_id(("model_popup", salt));
            if resp.clicked() {
                app.model_search.clear();
                ui.memory_mut(|m| m.toggle_popup(pop));
            }
            egui::popup_below_widget(ui, pop, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                ui.set_min_width(width.max(380.0));
                if model_list(ui, app, &list, model) {
                    changed = true;
                    ui.memory_mut(|m| m.close_popup());
                }
            });
            if p != Provider::Claude && p != Provider::Codex {
                if quiet(ui, "refresh").on_hover_text("Ask the provider for its models again").clicked() {
                    app.refresh_models(p, endpoint);
                }
            }
        }
        Listing::Loading => {
            ui.add(egui::Spinner::new().size(crate::theme::ts(14.0)));
            ui.label(RichText::new("Asking for its models...").color(FOG()).size(crate::theme::ts(12.5)));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        Listing::Failed(why) => {
            let before = model.clone();
            crate::widgets::add_named_text(ui, egui::TextEdit::singleline(model).hint_text("model id").desired_width(width.min(180.0)).font(text_font(13.5)), "Model id");
            changed = *model != before;
            if quiet(ui, "try again").clicked() {
                app.refresh_models(p, endpoint);
            }
            ui.label(RichText::new(crate::truncate(&why, 60)).color(AMBER()).size(crate::theme::ts(12.0))).on_hover_text(why);
        }
    }
    changed
}

// ------------------------------------------------------------------ small parts

fn label_row(ui: &mut egui::Ui, text: &str, required: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.label(RichText::new(text).color(CREAM()).size(crate::theme::ts(14.0)));
        if required {
            ui.label(RichText::new("*").color(CORAL()).size(crate::theme::ts(14.0)));
        }
    });
    ui.add_space(6.0);
}

/// A text field's frame: deep fill, a hairline, an amber ring when focused.
fn field(ui: &mut egui::Ui, w: f32, add: impl FnOnce(&mut egui::Ui) -> egui::Response) {
    let mut focused = false;
    let frame = egui::Frame::none()
        .fill(BG_DEEP())
        .stroke(Stroke::new(1.0_f32, BG_LINE()))
        .rounding(egui::Rounding::same(R_CARD))
        .inner_margin(egui::Margin::symmetric(14.0, 11.0))
        .show(ui, |ui| {
            ui.set_width((w - 28.0).max(60.0));
            focused = add(ui).has_focus();
        });
    if focused {
        ui.painter().rect_stroke(frame.response.rect, egui::Rounding::same(R_CARD), Stroke::new(1.5_f32, AMBER()));
    }
}

fn square_button(ui: &mut egui::Ui, icon: Icon, tip: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::click());
    let fill = if resp.hovered() { BG_CARD_HI() } else { BG_DEEP() };
    ui.painter().rect(r, egui::Rounding::same(R_CARD), fill, Stroke::new(1.0_f32, BG_LINE()));
    draw(ui.painter(), r.shrink(13.0), icon, AMBER(), 0.9);
    let t = tip.to_string();
    let resp = resp.on_hover_text(tip);
    resp.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &t));
    resp
}

fn starter_chip(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), text_font(12.5), Color32::PLACEHOLDER);
    let size = galley.size() + Vec2::new(32.0, 14.0);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.hovered() { BG_CARD_HI() } else { BG_CARD() };
    ui.painter().rect(r, egui::Rounding::same(R_INNER), fill, Stroke::NONE);
    draw(ui.painter(), Rect::from_center_size(egui::pos2(r.left() + 14.0, r.center().y), Vec2::splat(10.0)), Icon::Plus, FOG(), 0.8);
    let ink = if resp.hovered() { CREAM() } else { FOG() };
    ui.painter().galley(egui::pos2(r.left() + 24.0, r.center().y - galley.size().y / 2.0), galley, ink);
    let t = text.to_string();
    resp.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &t));
    resp
}

/// The main button: the accent's fill, its words in `on_accent()` (white on
/// a deep accent, dark ink on a bright one).
pub fn primary_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    // laid out in the placeholder colour, so the colour given when it is
    // painted is the one used (a set colour here would win over it)
    let galley = ui.painter().layout_no_wrap(label.to_string(), text_font(15.0), Color32::PLACEHOLDER);
    let size = Vec2::new(galley.size().x + 48.0, 44.0);
    let (r, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let base = crate::theme::accent_bright();
    let shade = |k: f32| Color32::from_rgb((base.r() as f32 * k).min(255.0) as u8, (base.g() as f32 * k).min(255.0) as u8, (base.b() as f32 * k).min(255.0) as u8);
    let fill = if !enabled {
        crate::theme::tinted(base, 70)
    } else if resp.is_pointer_button_down_on() {
        shade(0.9)
    } else if resp.hovered() {
        shade(1.06)
    } else {
        base
    };
    ui.painter().rect_filled(r, egui::Rounding::same(22.0), fill);
    let ink = crate::theme::on_accent();
    ui.painter().galley(r.center() - galley.size() / 2.0, galley, if enabled { ink } else { crate::theme::tinted(ink, 130) });
    let t = label.to_string();
    resp.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &t));
    resp
}

/// A few choices side by side; the chosen one sits on a raised tile.
pub fn segmented<T: Copy + PartialEq>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) {
    let w = ui.available_width();
    segmented_fixed(ui, value, options, w);
}

/// The same control at a set width (for a settings row).
/// How wide `segmented_fixed` draws: the width asked for, or more when the
/// widest word needs it at the person's text size.
pub fn segmented_width<T>(ui: &egui::Ui, options: &[(T, &str)], w: f32) -> f32 {
    let widest = options.iter().map(|(_, l)| ui.fonts(|f| f.layout_no_wrap(l.to_string(), text_font(13.5), FOG()).size().x)).fold(0.0_f32, f32::max);
    w.max(options.len() as f32 * (widest + 20.0) + 8.0)
}

pub fn segmented_fixed<T: Copy + PartialEq>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)], w: f32) {
    let w = segmented_width(ui, options, w);
    let h = (38.0_f32).max(ui.fonts(|f| f.row_height(&text_font(13.5))) + 18.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    ui.painter().rect(r, egui::Rounding::same(R_CARD), BG_DEEP(), Stroke::NONE);
    let cw = (w - 8.0) / options.len() as f32;
    for (i, (v, label)) in options.iter().enumerate() {
        let cell = Rect::from_min_size(egui::pos2(r.left() + 4.0 + i as f32 * cw, r.top() + 4.0), Vec2::new(cw, h - 8.0));
        let resp = ui.interact(cell, ui.id().with(("seg", *label)), Sense::click());
        let on = *value == *v;
        if on {
            ui.painter().rect(cell, egui::Rounding::same(R_INNER), BG_PANEL(), Stroke::NONE);
        } else if resp.hovered() {
            ui.painter().rect_filled(cell, egui::Rounding::same(R_INNER), crate::theme::wash(12));
        }
        ui.painter().text(cell.center(), egui::Align2::CENTER_CENTER, *label, text_font(13.5), if on { CREAM() } else { FOG() });
        if resp.clicked() {
            *value = *v;
        }
        let l = label.to_string();
        resp.widget_info(move || egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, &l));
    }
}

/// A small segmented control for a right-to-left row: options come right first.
fn segmented_small<T: Copy + PartialEq>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) {
    for (v, label) in options {
        let on = *value == *v;
        let galley = ui.painter().layout_no_wrap(label.to_string(), text_font(12.5), Color32::PLACEHOLDER);
        let (r, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(18.0, 12.0), Sense::click());
        if on {
            ui.painter().rect(r, egui::Rounding::same(R_INNER), BG_DEEP(), Stroke::NONE);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, egui::Rounding::same(8.0), crate::theme::wash(12));
        }
        ui.painter().galley(r.center() - galley.size() / 2.0, galley, if on { CREAM() } else { FOG() });
        if resp.clicked() {
            *value = *v;
        }
        let l = format!("Thinking {label}");
        resp.widget_info(move || egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, &l));
    }
}

fn disclosure(ui: &mut egui::Ui, open: bool, text: &str) -> egui::Response {
    // wraps when the column is narrower than the words
    let galley = ui.painter().layout(text.to_string(), text_font(13.5), Color32::PLACEHOLDER, (ui.available_width() - 26.0).max(80.0));
    let (r, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 26.0, (galley.size().y + 8.0).max(26.0)), Sense::click());
    let col = if resp.hovered() { CREAM() } else { FOG() };
    let c = egui::pos2(r.left() + 7.0, r.center().y);
    let pts = if open {
        vec![egui::pos2(c.x - 4.0, c.y - 2.0), egui::pos2(c.x, c.y + 2.5), egui::pos2(c.x + 4.0, c.y - 2.0)]
    } else {
        vec![egui::pos2(c.x - 2.0, c.y - 4.0), egui::pos2(c.x + 2.5, c.y), egui::pos2(c.x - 2.0, c.y + 4.0)]
    };
    ui.painter().add(egui::Shape::line(pts, Stroke::new(1.6_f32, col)));
    ui.painter().galley(egui::pos2(r.left() + 20.0, r.center().y - galley.size().y / 2.0), galley, col);
    let t = text.to_string();
    resp.widget_info(move || egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, open, &t));
    resp
}

fn switch_row(ui: &mut egui::Ui, title: &str, desc: &str, on: &mut bool) {
    ui.horizontal(|ui| {
        let w = ui.available_width() - 56.0;
        ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).color(CREAM()).size(crate::theme::ts(14.0)));
            ui.add(egui::Label::new(RichText::new(desc).color(FOG()).size(crate::theme::ts(12.5))).wrap());
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            labelled_switch(ui, on, AMBER(), title);
        });
    });
    ui.add_space(10.0);
}

// ------------------------------------------------------------------ words

/// The instructions written from the job and the name.
fn written_instructions(d: &Draft) -> String {
    let name = if d.name.trim().is_empty() { "this agent".to_string() } else { d.name.trim().to_string() };
    let job = d.prompt.trim();
    let p = job.to_lowercase();
    let mut rules: Vec<&str> = Vec::new();
    if p.contains("price") || p.contains("money") {
        rules.push("never quote or invent a price");
    }
    if p.contains("send") || p.contains("post") || p.contains("publish") || p.contains("repl") || p.contains("email") {
        rules.push("never send or post anything without my say-so");
    }
    if p.contains("source") || p.contains("research") {
        rules.push("link every claim to where you found it");
    }
    rules.push("ask before deleting anything");
    rules.push("say plainly when you're unsure or stuck");
    let tone = if p.contains("my voice") || p.contains("friendly") || p.contains("warm") {
        "warm and short, no corporate padding"
    } else {
        "plain sentences, numbers over impressions"
    };
    let job_line = if job.is_empty() { "help with whatever I ask".to_string() } else { job.trim_end_matches('.').to_string() };
    format!("You are {name}. Your job: {job_line}.\n\nVoice: {tone}.\n\nRules: {}.", rules.join("; "))
}

fn pick_name(seed: u64) -> String {
    const NAMES: [&str; 32] = [
        "Fennel", "Bramble", "Tamsin", "Juniper", "Rook", "Marlow", "Siskin", "Tarn", "Willa", "Corvid", "Hollis", "Merle",
        "Lark", "Ansel", "Nim", "Sorrel", "Petrel", "Dune", "Fen", "Aster", "Rue", "Kestrel", "Ollo", "Wren", "Pip", "Moss",
        "Clove", "Ember", "Basil", "Tilly", "Quinn", "Sable",
    ];
    NAMES[(seed % NAMES.len() as u64) as usize].to_string()
}

fn slug(name: &str) -> String {
    let s: String = name.trim().to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    if s.is_empty() {
        "agent".into()
    } else {
        s
    }
}

/// If the person changed the name and left the handle as it was made
/// ("@oldname"), keep the handle in step with the new name.
fn resync_handle(app: &mut App, old_name: &str) {
    let old_handle = format!("@{}", slug(old_name));
    if app.draft.handle.trim() == old_handle || app.draft.handle.trim().is_empty() {
        app.draft.handle = format!("@{}", slug(&app.draft.name));
    }
}

pub fn inline_field(ui: &mut egui::Ui, label: &str, value: &mut String, width: f32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(FOG()).size(crate::theme::ts(12.5)));
        let w = if width.is_finite() { width } else { ui.available_width() - 90.0 };
        egui::Frame::none()
            .fill(BG_DEEP())
            .rounding(R_INNER)
            .inner_margin(egui::Margin::symmetric(6.0, 3.0))
            .show(ui, |ui| {
                ui.set_width(w.max(80.0));
                crate::widgets::add_named_text(ui, egui::TextEdit::singleline(value).desired_width(f32::INFINITY).frame(false).font(text_font(13.0)), label);
            });
    });
}

/// Fill the sheet with a sample job and open More, for our own pictures.
pub fn demo_review(app: &mut App) {
    app.draft.prompt = STARTERS[0].1.to_string();
    app.draft.opened[1] = true;
}

fn finish(app: &mut App) {
    let mut d = app.draft.clone();
    d.name = d.name.trim().to_string();
    if !d.prompt.trim().is_empty() {
        d.role = crate::truncate(d.prompt.trim(), 80);
    }
    if !d.custom_instructions {
        d.instructions = written_instructions(&d);
    }
    if d.workspace.trim().is_empty() {
        d.workspace = format!("~/work/{}", slug(&d.name));
    }
    if d.handle.trim().is_empty() {
        d.handle = format!("@{}", slug(&d.name));
    }
    app.draft = d.clone();
    if let Some(id) = d.editing {
        if let Some(idx) = app.agents.iter().position(|a| a.id == id) {
            app.back_home(idx);
            let a = &mut app.agents[idx];
            a.second_opinion = d.second_opinion.clone().filter(|s| s.on);
            a.backups = d.backups.iter().filter(|b| !(b.provider == d.provider && b.endpoint == d.endpoint && b.model == d.model)).cloned().collect();
            a.name = d.name.clone();
            a.handle = d.handle.trim().to_string();
            a.seed = d.avatar_seed;
            a.palette = d.palette;
            a.outfit = d.outfit.clone();
            a.instructions = d.instructions.clone();
            if !d.role.trim().is_empty() {
                a.role = d.role.clone();
            }
            if a.provider != d.provider || a.endpoint != d.endpoint {
                a.engine_session = None;
                a.room_sessions.clear();
            }
            a.provider = d.provider;
            a.endpoint = d.endpoint;
            a.model = crate::model::pick_model(d.provider, &d.model);
            a.reasoning = d.reasoning;
            a.permission = d.permission;
            a.workspace = d.workspace.clone();
            a.auto_compact = d.auto_compact;
            a.notify = d.notify;
            a.browser_on = d.browser_on;
            a.web = d.browser_on;
            a.limit.usd = d.limit.usd;
            a.limit.tokens = d.limit.tokens;
            app.draft.open = false;
            app.limits_changed();
            app.say("Agent updated");
            return;
        }
    }
    app.add_agent_from_draft();
}

#[cfg(test)]
pub fn finish_for_test(app: &mut App) {
    finish(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One frame of the whole window, with a mouse click at `at`.
    fn frame_with_click(ctx: &egui::Context, app: &mut App, at: egui::Pos2, mut before: impl FnMut(&mut App)) {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1400.0, 900.0)));
        input.events = vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() },
            egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() },
        ];
        let _ = ctx.run(input, |ctx| {
            before(app);
            crate::home::frame(ctx, app);
        });
    }

    #[test]
    fn the_new_agent_page_stays_open_until_moved_in_or_cancelled() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::demo();
        app.onboarded = true;
        let preview = egui::pos2(1000.0, 450.0); // on the bird's room, right of the form
        frame_with_click(&ctx, &mut app, preview, |app| open_draft(app));
        assert!(app.draft.open, "the page closed on the click that opened it");
        frame_with_click(&ctx, &mut app, preview, |_| {});
        assert!(app.draft.open, "a click on the preview closed the page");
        let _ = ctx.run(egui::RawInput { events: vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }], ..Default::default() }, |ctx| crate::home::frame(ctx, &mut app));
        assert!(!app.draft.open, "Escape should cancel");
    }

    #[test]
    fn a_new_agent_needs_only_a_name_and_gets_instructions_from_its_job() {
        let mut app = App::demo();
        let before = app.agents.len();
        open_draft(&mut app);
        assert!(!app.draft.name.is_empty(), "a name is suggested");
        app.draft.name = "Lark".into();
        app.draft.handle = "@lark".into();
        app.draft.prompt = "Watch my inbox and draft replies, ask before sending".into();
        finish(&mut app);
        assert_eq!(app.agents.len(), before + 1);
        let a = app.agents.last().unwrap();
        assert_eq!(a.handle, "@lark");
        assert!(a.instructions.starts_with("You are Lark. Your job: Watch my inbox"), "{}", a.instructions);
        assert!(a.instructions.contains("never send or post anything without my say-so"));
        assert_eq!(a.workspace, "~/work/lark");
        assert!(a.permission == Permission::Ask, "Ask first is the default");
        assert!(!app.draft.open);
    }

    #[test]
    fn make_all_three_and_start_opens_their_first_room() {
        let mut app = App::demo();
        app.clear_demo();
        crate::creator::make_flock_and_room(&mut app);
        assert_eq!(app.agents.len(), 3);
        let room = app.channels.last().expect("a room");
        assert_eq!(room.name, format!("# {FIRST_ROOM}"));
        assert_eq!(room.members.len(), 3, "all three birds are in it");
        assert!(app.tab == Tab_::Channels, "the room is on screen");
        assert!(app.agents.iter().all(|a| a.permission == Permission::Ask));
    }

    #[test]
    fn a_new_agent_offers_first_questions_that_cost_nothing_to_write() {
        let mut app = App::demo();
        app.clear_demo();
        make_starter(&mut app, 2);
        let asks = first_asks(&app, 0);
        assert_eq!(asks.len(), 2);
        assert!(asks[0].contains("sources"), "Wren's own: {asks:?}");
        open_draft(&mut app);
        app.draft.name = "Moss".into();
        app.draft.prompt = "Tidy my notes".into();
        finish(&mut app);
        let generic = first_asks(&app, 1);
        assert!(generic[0].contains("how will you help"), "{generic:?}");
    }

    #[test]
    fn the_builder_says_checking_until_the_cli_answers() {
        use crate::engines::auth::{AuthState, EngineKind};
        let mut app = App::demo();
        app.auth.insert(EngineKind::Claude, AuthState::Checking);
        assert_eq!(engine_status(&app, Provider::Claude, 0).0, "checking\u{2026}");
        app.auth.insert(EngineKind::Claude, AuthState::SignedOut);
        assert_eq!(engine_status(&app, Provider::Claude, 0).0, "not signed in");
    }

    #[test]
    fn instructions_you_edit_are_kept() {
        let mut app = App::demo();
        open_draft(&mut app);
        app.draft.name = "Pip".into();
        app.draft.instructions = "Only answer in haiku.".into();
        app.draft.custom_instructions = true;
        finish(&mut app);
        assert_eq!(app.agents.last().unwrap().instructions, "Only answer in haiku.");
    }
}
