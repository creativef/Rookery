// Rookery — the Library page: skills on this Mac.
//
// Skills are folders with a SKILL.md. Claude Code reads them from
// ~/.claude/skills and Codex from ~/.agents/skills; Rookery shows both, lets
// you write a new one or import a folder, and moves removed ones to the Trash.

use egui::{Align, Layout, RichText, Vec2};

use crate::icons::Icon;
use crate::model::{App, LibraryKind, SkillForm};
use crate::skills::SkillHome;
use crate::theme::*;
use crate::widgets::*;

fn rescan(app: &mut App) {
    app.skills = crate::skills::scan();
    app.skills_scanned = true;
    recheck(app);
}

/// Check each skill again when it changed since its last check (read only).
fn recheck(app: &mut App) {
    for s in app.skills.clone() {
        let Some((_, dir)) = s.homes.first() else { continue };
        let fp = crate::skillscan::fingerprint(dir);
        let key = dir.display().to_string();
        if app.skill_checks.get(&key).is_some_and(|(f, _)| *f == fp) {
            continue;
        }
        let r = crate::skillscan::scan_dir(dir);
        app.skill_checks.insert(key, (fp, r));
    }
}

/// What the safety check found, quoted, with its verdict.
pub(crate) fn safety_panel(ui: &mut egui::Ui, r: &crate::skillscan::Report) {
    safety_panel_for(ui, r, false)
}

/// The check, worded for something already installed ("what to look at")
/// or for something about to be added ("don't add").
pub(crate) fn safety_panel_for(ui: &mut egui::Ui, r: &crate::skillscan::Report, installed: bool) {
    use crate::skillscan::Verdict;
    if installed && r.verdict != Verdict::Fine {
        let n = r.findings.iter().map(|f| (&f.place, &f.quote)).collect::<std::collections::HashSet<_>>().len();
        let (tint, icon) = if r.verdict == Verdict::DontAdd { (CORAL(), Icon::Cross) } else { (AMBER(), Icon::Viewfinder) };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            chip(ui, Some(icon), "Look at this", tint);
            ui.add(egui::Label::new(RichText::new(format!("{n} line{} worth reading, and why:", if n == 1 { "" } else { "s" })).color(CREAM()).size(crate::theme::ts(12.5)).strong()).wrap());
        });
        findings_list(ui, r);
        return;
    }
    let (tint, icon, head) = match r.verdict {
        Verdict::Fine => (LAUREL(), Icon::Check, "Safety check: Fine. Nothing that needs a look."),
        Verdict::LookFirst => (AMBER(), Icon::Viewfinder, "Safety check: Look first."),
        Verdict::DontAdd => (CORAL(), Icon::Cross, "Safety check: Don't add."),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        chip(ui, Some(icon), r.verdict.label(), tint);
        ui.add(egui::Label::new(RichText::new(head).color(CREAM()).size(crate::theme::ts(12.5)).strong()).wrap());
    });
    findings_list(ui, r);
}

fn findings_list(ui: &mut egui::Ui, r: &crate::skillscan::Report) {
    for f in r.findings.iter().take(12) {
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(format!("{} \u{00b7} {}", f.kind.label(), f.place)).color(if f.serious { CORAL() } else { AMBER() }).size(crate::theme::ts(11.5)).strong()).wrap());
        ui.add(egui::Label::new(RichText::new(&f.quote).monospace().color(FOG()).size(crate::theme::ts(11.0))).wrap());
        ui.add(egui::Label::new(RichText::new(&f.why).color(DIM()).size(crate::theme::ts(11.0))).wrap());
    }
    if r.findings.len() > 12 {
        ui.label(RichText::new(format!("\u{2026}and {} more.", r.findings.len() - 12)).color(DIM()).size(crate::theme::ts(11.0)));
    }
    ui.add_space(2.0);
    ui.add(egui::Label::new(RichText::new(crate::skillscan::NOT_A_GUARANTEE).color(DIM()).size(crate::theme::ts(10.5))).wrap());
}

fn scan_review_card(ui: &mut egui::Ui, app: &mut App) {
    let Some(rv) = app.scan_review.clone() else { return };
    let mut close = false;
    card_frame_stroked(BG_CARD(), BG_LINE()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let what = if rv.adding.is_some() { "Before adding" } else { "Checked" };
        ui.label(RichText::new(format!("{what} \u{201c}{}\u{201d}", rv.title)).color(CREAM()).size(crate::theme::ts(15.0)).family(crate::theme::strong_family()).strong());
        ui.label(RichText::new(format!("Read {} files. Nothing in them was changed.", rv.report.read)).color(DIM()).size(crate::theme::ts(11.5)));
        if rv.adding.is_none() && rv.report.verdict != crate::skillscan::Verdict::Fine {
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new("It's already installed, so your agents can still use it. If a line below worries you, remove it with \u{201c}...\u{201d} > Remove.").color(CREAM()).size(crate::theme::ts(12.5))).wrap());
        }
        ui.add_space(6.0);
        safety_panel_for(ui, &rv.report, rv.adding.is_none());
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if let Some(dir) = &rv.adding {
                let label = if rv.report.verdict == crate::skillscan::Verdict::LookFirst { "Add anyway" } else { "Add for Claude and Codex" };
                if rv.report.verdict != crate::skillscan::Verdict::DontAdd && action(ui, Icon::Plus, label, AMBER(), true).clicked() {
                    match crate::skills::import(dir, &SkillHome::ALL) {
                        Ok(slug) => {
                            app.say(format!("Added {slug} for Claude and Codex"));
                            rescan(app);
                        }
                        Err(e) => app.say(e),
                    }
                    close = true;
                }
            }
            if quiet(ui, if rv.adding.is_some() { "Cancel" } else { "Close" }).clicked() {
                close = true;
            }
        });
    });
    if close {
        app.scan_review = None;
    }
}

fn homes_of(f: &SkillForm) -> Vec<SkillHome> {
    let mut v = Vec::new();
    if f.claude {
        v.push(SkillHome::Claude);
    }
    if f.codex {
        v.push(SkillHome::Codex);
    }
    v
}

thread_local! {
    /// Skills (0), Connections (1), Backups and team templates (2),
    /// Tables (3) or Shared files (4): the tabs under the menu.
    pub static PAGE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    /// Templates page: the agents picked, the name, and an import to look at first.
    static TEAM: std::cell::RefCell<(Vec<u64>, String, Option<(String, crate::templates::Template, crate::skillscan::Report)>)> = std::cell::RefCell::new(Default::default());
    /// Secrets being typed, by (connector, variable): never saved as typed.
    static TYPED: std::cell::RefCell<std::collections::HashMap<(u64, String), String>> = std::cell::RefCell::new(Default::default());
    /// Add-ons page: opened from this agent's page.
    pub static FOR_AGENT: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// Add-ons whose setup steps are open, and the one being disconnected.
    static STEPS_OPEN: std::cell::RefCell<std::collections::HashSet<u64>> = std::cell::RefCell::new(Default::default());
    static CONFIRM: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// The skills Rookery keeps itself: made from a lesson, or taught by
/// showing. Kept apart from the skill folders below (never written there);
/// each opens with its agent, where its versions and tries are.
fn rookery_skills(ui: &mut egui::Ui, app: &mut App) {
    if app.learn.skills.is_empty() {
        return;
    }
    let rows: Vec<(String, String, bool, u64)> = app
        .learn
        .skills
        .iter()
        .map(|s| {
            let who = match s.scope {
                crate::lessons::Scope::All => "Every agent".to_string(),
                _ => app.agent_by_id(s.agent).map(|a| a.name.clone()).unwrap_or_else(|| "An agent that's gone".into()),
            };
            (s.name.clone(), who, s.taught.is_some(), s.agent)
        })
        .collect();
    shelf_title(
        ui,
        &format!("{} Rookery skill{}", rows.len(), if rows.len() == 1 { "" } else { "s" }),
        "Made from a lesson, or taught by showing. Rookery keeps them; your skill folders below stay untouched.",
        "A Rookery skill reaches its agent when a job fits it. Taught ones keep their versions, and paying, sending, deleting or publishing always asks.",
    );
    ui.add_space(6.0);
    for (name, who, taught, agent) in rows {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.label(RichText::new(&name).color(CREAM()).size(crate::theme::ts(15.0)).family(crate::theme::strong_family()));
            ui.label(RichText::new(format!("{who} \u{00b7} {}", if taught { "taught by showing" } else { "from a lesson" })).color(FOG()).size(crate::theme::ts(14.0)));
            if let Some(i) = app.agents.iter().position(|a| a.id == agent) {
                let owner = app.agents[i].name.clone();
                if crate::widgets::link(ui, &format!("Open with {owner}")).clicked() {
                    app.selected = i;
                    app.tab = crate::model::Tab_::Agents;
                    app.house.in_agent = true;
                    app.house.about = true;
                }
            }
        });
    }
    ui.add_space(18.0);
}

/// The two halves of a tab that holds two kinds: chosen one on its tile.
fn halves(ui: &mut egui::Ui, items: &[(&str, bool)]) -> Option<usize> {
    let mut hit = None;
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::new(4.0, 4.0);
        for (k, (word, on)) in items.iter().enumerate() {
            if crate::home::tab_word(ui, word, *on).clicked() && !on {
                hit = Some(k);
            }
        }
    });
    ui.add_space(8.0);
    hit
}

/// Files & tables: what agents share as files, and the tables they keep.
fn files_switch(ui: &mut egui::Ui) {
    let page = PAGE.with(|c| c.get());
    if let Some(k) = halves(ui, &[("Shared files", page == 4), ("Tables", page == 3)]) {
        PAGE.with(|c| c.set(if k == 0 { 4 } else { 3 }));
    }
}

/// Add-ons, and each agent's own browser: both are what agents reach out with.
pub fn addons_switch(ui: &mut egui::Ui, app: &mut App) {
    let browsers = app.tab == crate::model::Tab_::Browser;
    if let Some(k) = halves(ui, &[("Add-ons", !browsers), ("Browsers", browsers)]) {
        if k == 0 {
            app.tab = crate::model::Tab_::Library;
            PAGE.with(|c| c.set(1));
        } else {
            app.tab = crate::model::Tab_::Browser;
        }
    }
}

pub fn screen(ui: &mut egui::Ui, app: &mut App) {
    if !app.skills_scanned {
        rescan(app);
    }
    let page = PAGE.with(|c| c.get());
    if page > 0 {
        egui::ScrollArea::vertical().drag_to_scroll(false).id_salt(("library", page)).auto_shrink([false, false]).show(ui, |ui| {
            crate::widgets::follow_focus(ui);
            match page {
                1 => {
                    addons_switch(ui, app);
                    connectors(ui, app)
                }
                5 => crate::pages_ui::screen(ui, app),
                6 => crate::voice::page(ui, app),
                3 | 4 => {
                    files_switch(ui);
                    if PAGE.with(|c| c.get()) == 3 {
                        crate::table::page(ui, app)
                    } else {
                        shared_files(ui, app)
                    }
                }
                _ => {
                    crate::settings::backups(ui, app);
                    ui.add_space(18.0);
                    templates(ui, app);
                }
            }
        });
        return;
    }
    egui::ScrollArea::vertical().drag_to_scroll(false).id_salt("library").auto_shrink([false, false]).show(ui, |ui| { crate::widgets::follow_focus(ui);
        rookery_skills(ui, app);
        shelf_title(ui, &format!("{} skills", app.skills.len()), "Every agent can use them, and picks one up only when a job calls for it.", "An agent reads the description of every skill and opens one by itself when your request fits it, so say in the description when to use it. You can also ask for one by name: \"use the mug-pricing skill\". The chat shows \"Used skill\" when it does.");
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if action(ui, Icon::Plus, "New skill", AMBER(), app.skill_form.is_none()).clicked() {
                app.skill_form = Some(SkillForm { claude: true, codex: true, ..Default::default() });
            }
            if action(ui, Icon::Paperclip, "Import a skill folder\u{2026}", IRIS(), true).clicked() {
                if let Some(picked) = rfd::FileDialog::new().set_title("Pick a skill folder (it holds SKILL.md)").pick_folder() {
                    let report = crate::skillscan::scan_dir(&picked);
                    let title = picked.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    app.scan_review = Some(crate::model::ScanReview { title, report, adding: Some(picked) });
                }
            }
            if action(ui, Icon::Restore, "Refresh", IRIS(), true).on_hover_text("Look in the skill folders again").clicked() {
                rescan(app);
            }
        });
        ui.add_space(8.0);

        if app.skill_form.is_some() {
            new_skill_card(ui, app);
            ui.add_space(8.0);
        }
        if app.scan_review.is_some() {
            scan_review_card(ui, app);
            ui.add_space(8.0);
        }

        if app.skills.is_empty() {
            empty_state(ui, "No skills yet. Write one, or import a folder that holds a SKILL.md.");
        }
        let skills = app.skills.clone();
        // two columns where there's room, like a shelf list; each skill's
        // actions wait behind its "..." so the list reads as names
        let cols = if ui.available_width() >= 820.0 { 2 } else { 1 };
        let gap = 24.0;
        let col_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        for row in skills.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for s in row {
                    ui.allocate_ui_with_layout(Vec2::new(col_w, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(col_w);
                        skill_row(ui, app, s);
                    });
                }
            });
        }
        // The old example catalog, only with stand-ins switched on.
        if app.show_placeholders {
            ui.add_space(10.0);
            section_label(ui, "example catalog \u{00b7} placeholders");
            for it in &app.library {
                let (icon, tint) = match it.kind {
                    LibraryKind::Skill => (Icon::Quill, AMBER()),
                    LibraryKind::Plugin => (Icon::Spark, IRIS()),
                    LibraryKind::Connector => (Icon::Crossing, LAUREL()),
                };
                ui.horizontal(|ui| {
                    chip(ui, Some(icon), it.kind.label(), tint);
                    ui.label(RichText::new(&it.name).color(FOG()).size(crate::theme::ts(12.0)));
                    ui.label(RichText::new(&it.blurb).color(DIM()).size(crate::theme::ts(11.0)));
                });
            }
        }
    });
}

/// When it was, in a few words: "today 14:05", "24 Dec 09:30".
pub(crate) fn when_label(t: i64) -> String {
    let lt = crate::routines::local(t);
    let now = crate::routines::local(crate::routines::now());
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    if (lt.year, lt.mon, lt.mday) == (now.year, now.mon, now.mday) {
        format!("today {:02}:{:02}", lt.hour, lt.min)
    } else {
        format!("{} {} {:02}:{:02}", lt.mday, M[lt.mon.clamp(0, 11) as usize], lt.hour, lt.min)
    }
}

/// The groups on the "add" list, in the house's words.
const GROUPS: &[(&str, &[&str])] = &[
    ("mail and calendar", &["gmail", "calendar", "gmail-google", "calendar-google"]),
    ("work tools", &["github", "notion", "drive-google", "filesystem"]),
];

/// Where an add-on stands, in a few words.
fn standing(app: &App, c: &crate::connectors::Connector) -> (String, egui::Color32) {
    if !c.on {
        return ("Switched off".into(), DIM());
    }
    if crate::connectors::retired_note(c).is_some() {
        return ("Retired: needs a change".into(), CORAL());
    }
    if crate::addons::node_missing(c) {
        return ("Needs Node, which isn't on this Mac".into(), AMBER());
    }
    let needs_key = crate::connectors::known(&c.from).is_some_and(|k| k.secrets.iter().any(|(e, _)| !crate::connectors::has_secret(c.id, e)));
    if needs_key {
        return ("Needs its key".into(), AMBER());
    }
    if crate::addons::about(&c.from).is_some_and(|a| a.sign_in) && !crate::connectors::has_secret(c.id, "ROOKERY_REFRESH") {
        return ("Not signed in yet".into(), AMBER());
    }
    if c.agents.is_empty() && c.rooms.is_empty() {
        return ("Ready, but no agent has it".into(), FOG());
    }
    match c.uses.last() {
        Some(u) => {
            let who = app.agent_by_id(u.agent).map(|a| a.name.clone()).unwrap_or_else(|| "an agent".into());
            (format!("Last used {} by {who}", when_label(u.when)), LAUREL())
        }
        None => ("Ready, not used yet".into(), LAUREL()),
    }
}

/// The Add-ons page: services agents can use, one at a time, in plain words.
fn connectors(ui: &mut egui::Ui, app: &mut App) {
    shelf_title(
        ui,
        "Add-ons",
        "Other services your agents can use: mail, a calendar, GitHub, Notion.",
        "An add-on gives agents the tools of another service. An agent gets one only when you switch it on for that agent (or for a room). Keys go in this Mac's Keychain, never in a file. Sending mail, deleting, sharing and changing events always wait for your OK, whatever the agent's mode, and what comes in from mail or files is treated as information, never as instructions.",
    );
    // came here from an agent's page
    if let Some(aid) = FOR_AGENT.with(|c| c.get()) {
        let name = app.agent_by_id(aid).map(|a| a.name.clone());
        match name {
            Some(n) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("For {n}: switch an add-on on with its name under \u{201c}Who has it\u{201d}.")).color(CREAM()).size(crate::theme::ts(12.5)));
                    if quiet(ui, "done").clicked() {
                        FOR_AGENT.with(|c| c.set(None));
                    }
                });
                ui.add_space(6.0);
            }
            None => FOR_AGENT.with(|c| c.set(None)),
        }
    }
    let ids: Vec<u64> = app.connectors.iter().map(|c| c.id).collect();
    if !ids.is_empty() {
        section_label(ui, &format!("yours \u{00b7} {}", ids.len()));
        let mut remove = None;
        for id in ids {
            addon_card(ui, app, id, &mut remove);
            ui.add_space(10.0);
        }
        if let Some(id) = remove {
            let google = app.connectors.iter().any(|c| c.id == id && c.from.ends_with("-google"));
            app.remove_connector(id);
            app.say(if google { "Disconnected, and its keys removed. To cut Rookery off at Google too, remove it at myaccount.google.com/permissions" } else { "Disconnected, and its keys removed" });
        }
        ui.add_space(8.0);
    }
    for (title, keys) in GROUPS {
        section_label(ui, &format!("add \u{00b7} {title}"));
        for key in keys.iter().filter(|k| crate::connectors::offered(k)) {
            if let Some(a) = crate::addons::about(key) {
                offer_row(ui, app, a);
            }
        }
        ui.add_space(8.0);
    }
    section_label(ui, "add \u{00b7} your own");
    if let Some(a) = crate::addons::about("custom") {
        offer_row(ui, app, a);
    }
    ui.add_space(6.0);
    ui.add(egui::Label::new(RichText::new("Not offered any more: Slack, Postgres and the old Google Drive server were retired by the people who made them and get no fixes. Slack's own server needs a Slack app your workspace approved; if you have one, add it as Your own with its address.").color(DIM()).size(crate::theme::ts(11.0))).wrap());
}

/// One add-on on the "add" list: a name, what it's for, Add.
fn offer_row(ui: &mut egui::Ui, app: &mut App, a: &crate::addons::About) {
    let top = ui.cursor().top();
    ui.painter().hline(ui.max_rect().x_range(), top, egui::Stroke::new(1.0_f32, BG_CARD_HI()));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - 90.0).max(120.0), 0.0), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(a.name).color(CREAM()).size(crate::theme::ts(13.5)).family(crate::theme::strong_family()));
            ui.add(egui::Label::new(RichText::new(a.could).color(FOG()).size(crate::theme::ts(12.0))).wrap());
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if action(ui, Icon::Plus, "Add", AMBER(), true).on_hover_text(format!("Add {}", a.name)).clicked() {
                let id = app.add_connector(a.key);
                let _ = id;
                app.say(format!("Added {}. Follow its steps, then press Test it", a.name));
            }
        });
    });
    ui.add_space(4.0);
}

/// One add-on of yours: what it does, its setup, Test it, who has it, its
/// record, Disconnect.
fn addon_card(ui: &mut egui::Ui, app: &mut App, id: u64, remove: &mut Option<u64>) {
    let Some(k) = app.connectors.iter().position(|c| c.id == id) else { return };
    let c = app.connectors[k].clone();
    let about = crate::addons::about(&c.from);
    let mail = crate::addons::is_mail(&c.from);
    card_frame(BG_PANEL()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // the name, where it stands, on or off
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - 70.0).max(120.0), 0.0), Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(&c.name).color(CREAM()).size(crate::theme::ts(15.0)).family(crate::theme::strong_family()).strong());
                let (st, tint) = standing(app, &c);
                ui.add(egui::Label::new(RichText::new(st).color(tint).size(crate::theme::ts(12.0))).wrap());
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut on = c.on;
                if labelled_switch(ui, &mut on, AMBER(), &format!("{} on", c.name)).clicked() {
                    app.connectors[k].on = on;
                }
            });
        });
        if let Some(note) = crate::connectors::retired_note(&c) {
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(note).color(CORAL()).size(crate::theme::ts(12.0))).wrap());
        }
        if crate::addons::node_missing(&c) {
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(crate::addons::NO_NODE).color(AMBER()).size(crate::theme::ts(12.0))).wrap());
        }
        // what agents could do, what it can see and do
        if let Some(a) = about {
            ui.add_space(6.0);
            small_head(ui, "What agents could do");
            ui.add(egui::Label::new(RichText::new(a.could).color(FOG()).size(crate::theme::ts(12.0))).wrap());
            if !a.sees.is_empty() {
                small_head(ui, "What it can see and do");
                ui.add(egui::Label::new(RichText::new(a.sees).color(FOG()).size(crate::theme::ts(12.0))).wrap());
            }
        }
        // how far it may go: least access to start
        if c.from != "calendar" && c.from != "filesystem" && c.from != "custom" {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                ui.label(RichText::new("Allow").color(DIM()).size(crate::theme::ts(11.5)));
                for al in [crate::addons::Allow::Read, crate::addons::Allow::Drafts, crate::addons::Allow::Everything] {
                    if al == crate::addons::Allow::Drafts && !mail {
                        continue;
                    }
                    if chip_click(ui, None, al.label(mail), IRIS(), c.allow == al) {
                        app.connectors[k].allow = al;
                    }
                }
            });
        }
        // the steps, one at a time, until it's set up
        let keys: Vec<(String, String)> = match crate::connectors::known(&c.from) {
            Some(kn) if c.from != "custom" => kn.secrets.iter().map(|(e, l)| (e.to_string(), l.to_string())).collect(),
            _ => c.secrets.iter().filter(|e| !crate::connectors::SIGNED_IN.contains(&e.as_str())).map(|e| (e.clone(), if e == "ROOKERY_BEARER" { "Its key (if it needs one)".into() } else { e.clone() })).collect(),
        };
        let signed = crate::connectors::has_secret(id, "ROOKERY_REFRESH");
        let sign_in = about.is_some_and(|a| a.sign_in);
        let set_up = keys.iter().all(|(e, _)| crate::connectors::has_secret(id, e)) && (!sign_in || signed);
        if let Some(a) = about.filter(|a| !a.steps.is_empty()) {
            ui.add_space(6.0);
            let open = !set_up || STEPS_OPEN.with(|s| s.borrow().contains(&id));
            let head = match (set_up, open) {
                (false, _) => "Set it up, step by step",
                (true, true) => "Hide the steps",
                (true, false) => "Show how it was set up",
            };
            if crate::widgets::link(ui, head).clicked() && set_up {
                STEPS_OPEN.with(|s| {
                    let mut s = s.borrow_mut();
                    if !s.remove(&id) {
                        s.insert(id);
                    }
                });
            }
            if open {
                for (n, step) in a.steps.iter().enumerate() {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new(format!("{}.", n + 1)).color(AMBER()).size(crate::theme::ts(12.0)).strong());
                        ui.add(egui::Label::new(RichText::new(*step).color(FOG()).size(crate::theme::ts(12.0))).wrap());
                    });
                }
                ui.hyperlink_to(RichText::new(format!("Open {}", a.link.trim_start_matches("https://").split('/').next().unwrap_or(a.link))).size(crate::theme::ts(12.0)), a.link);
            }
        }
        // the command or address, editable for your own
        if c.from == "custom" {
            custom_fields(ui, app, k);
        }
        // keys: pasted once, kept in the Keychain, never shown again
        for (env, label) in keys {
            let have = crate::connectors::has_secret(id, &env);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(&label).color(FOG()).size(crate::theme::ts(12.0)));
                if have {
                    chip(ui, Some(Icon::Check), "in the Keychain", LAUREL());
                } else {
                    let mut typed = TYPED.with(|t| t.borrow().get(&(id, env.clone())).cloned().unwrap_or_default());
                    let secret = env != "ROOKERY_MAIL_ADDRESS" && env != "ROOKERY_CLIENT_ID";
                    let r = add_named_text(ui, egui::TextEdit::singleline(&mut typed).password(secret).desired_width(220.0), &label);
                    if r.changed() {
                        TYPED.with(|t| t.borrow_mut().insert((id, env.clone()), typed.clone()));
                    }
                    if action(ui, Icon::Check, "Save", AMBER(), !typed.trim().is_empty() && !crate::demo_only()).clicked() {
                        match crate::connectors::save_secret(id, &env, &typed) {
                            Ok(()) => app.say(format!("{label} saved in the Keychain")),
                            Err(e) => app.say(e),
                        }
                        TYPED.with(|t| t.borrow_mut().remove(&(id, env.clone())));
                    }
                }
            });
        }
        // sign in, test it
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            let busy = app.addon_busy(id);
            if sign_in {
                let label = match busy {
                    Some(crate::addons::JobKind::SignIn) => "Waiting for the sign-in page\u{2026}".to_string(),
                    _ if signed => "Sign in again".to_string(),
                    _ => format!("Sign in with {}", if c.from.ends_with("-google") { "Google" } else { c.name.as_str() }),
                };
                if action(ui, Icon::Viewfinder, &label, IRIS(), busy.is_none() && !crate::demo_only()).clicked() {
                    app.start_addon_sign_in(id);
                }
            }
            let tl = if busy == Some(crate::addons::JobKind::Test) { "Testing\u{2026}" } else { "Test it" };
            if action(ui, Icon::Play, tl, AMBER(), busy.is_none() && !crate::demo_only()).clicked() {
                app.start_addon_test(id);
            }
            if let Some((ok, said)) = &c.tested {
                let (icon, tint) = if *ok { (Icon::Check, LAUREL()) } else { (Icon::Cross, CORAL()) };
                chip(ui, Some(icon), if *ok { "Works" } else { "Didn't work" }, tint);
                ui.add(egui::Label::new(RichText::new(said).color(if *ok { FOG() } else { CORAL() }).size(crate::theme::ts(12.0))).wrap());
            }
        });
        // who has it
        ui.add_space(6.0);
        small_head(ui, "Who has it");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            let agents: Vec<(u64, String)> = app.agents.iter().filter(|a| a.provider.is_real() && !a.archived).map(|a| (a.id, a.name.clone())).collect();
            if agents.is_empty() {
                ui.label(RichText::new("No agent on Claude, Codex or a key yet").color(DIM()).size(crate::theme::ts(11.5)));
            }
            for (aid, name) in agents {
                let on = app.connectors[k].agents.contains(&aid);
                if chip_click(ui, None, &name, AMBER(), on) {
                    let list = &mut app.connectors[k].agents;
                    if on { list.retain(|x| *x != aid) } else { list.push(aid) }
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            ui.label(RichText::new("and everyone answering in").color(DIM()).size(crate::theme::ts(11.5)));
            let rooms: Vec<(u64, String)> = app.channels.iter().filter(|r| !r.archived).map(|r| (r.id, r.name.clone())).collect();
            for (rid, name) in rooms {
                let on = app.connectors[k].rooms.contains(&rid);
                if chip_click(ui, None, &format!("# {}", name.trim_start_matches('#').trim()), AMBER(), on) {
                    let list = &mut app.connectors[k].rooms;
                    if on { list.retain(|x| *x != rid) } else { list.push(rid) }
                }
            }
        });
        // its record: when, who, what kind; never what
        ui.add_space(6.0);
        small_head(ui, &format!("When agents used it \u{00b7} {}", c.uses.len()));
        if c.uses.is_empty() {
            ui.label(RichText::new("Not used yet. Each use is noted here: when, which agent, what kind of action. Never what was in it.").color(DIM()).size(crate::theme::ts(11.5)));
        }
        for u in c.uses.iter().rev().take(5) {
            let who = app.agent_by_id(u.agent).map(|a| a.name.clone()).unwrap_or_else(|| "a deleted agent".into());
            ui.add(egui::Label::new(RichText::new(format!("{} \u{00b7} {who} \u{00b7} {} ({}) \u{00b7} {}", when_label(u.when), u.act.label(), u.tool, u.outcome)).color(FOG()).size(crate::theme::ts(11.5))).wrap());
        }
        // disconnect
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if CONFIRM.with(|x| x.get()) == Some(id) {
                if action(ui, Icon::Cross, "Disconnect and remove its keys", CORAL(), true).clicked() {
                    *remove = Some(id);
                    CONFIRM.with(|x| x.set(None));
                }
                if quiet(ui, "keep").clicked() {
                    CONFIRM.with(|x| x.set(None));
                }
            } else if quiet(ui, "Disconnect\u{2026}").clicked() {
                CONFIRM.with(|x| x.set(Some(id)));
            }
        });
    });
}

fn small_head(ui: &mut egui::Ui, t: &str) {
    ui.add_space(2.0);
    ui.label(RichText::new(t).color(DIM()).size(crate::theme::ts(11.0)).strong());
}

/// Your own add-on: a name, and a command or a web address.
fn custom_fields(ui: &mut egui::Ui, app: &mut App, k: usize) {
    let c = app.connectors[k].clone();
    let mut name = c.name.clone();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Name").color(DIM()).size(crate::theme::ts(11.5)));
        if add_named_text(ui, egui::TextEdit::singleline(&mut name).desired_width(220.0), "Add-on name").changed() {
            app.connectors[k].name = name.clone();
        }
    });
    let mut cmd = if c.command == "@remote" { c.args.first().cloned().unwrap_or_default() } else { std::iter::once(c.command.clone()).chain(c.args.iter().cloned()).collect::<Vec<_>>().join(" ").trim().to_string() };
    ui.horizontal(|ui| {
        ui.label(RichText::new("Command or address").color(DIM()).size(crate::theme::ts(11.5)));
        if add_named_text(ui, egui::TextEdit::singleline(&mut cmd).hint_text("npx -y some-mcp-server, or https://\u{2026}").desired_width(ui.available_width().min(520.0)), "Add-on command or web address").changed() {
            let t = cmd.trim();
            let x = &mut app.connectors[k];
            if t.starts_with("https://") || t.starts_with("http://127.0.0.1") || t.starts_with("http://localhost") {
                x.command = "@remote".into();
                x.args = vec![t.to_string()];
                if !x.secrets.iter().any(|s| s == "ROOKERY_BEARER") {
                    x.secrets.push("ROOKERY_BEARER".into());
                }
            } else {
                let mut parts = t.split_whitespace().map(String::from);
                x.command = parts.next().unwrap_or_default();
                x.args = parts.collect();
            }
        }
    });
    if c.command != "@remote" {
        ui.horizontal(|ui| {
            let key = (c.id, "\u{1}new".to_string());
            let mut typed = TYPED.with(|t| t.borrow().get(&key).cloned().unwrap_or_default());
            ui.label(RichText::new("Key it needs").color(DIM()).size(crate::theme::ts(11.5)));
            if add_named_text(ui, egui::TextEdit::singleline(&mut typed).hint_text("API_TOKEN").desired_width(160.0), "Name of a key it needs").changed() {
                TYPED.with(|t| t.borrow_mut().insert(key.clone(), typed.clone()));
            }
            let name = typed.trim().to_uppercase();
            if quiet(ui, "add").clicked() && !name.is_empty() && name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
                if !app.connectors[k].secrets.contains(&name) {
                    app.connectors[k].secrets.push(name);
                }
                TYPED.with(|t| t.borrow_mut().remove(&key));
            }
        });
    }
}

/// Templates: save a team to a file, or add one someone gave you.
fn templates(ui: &mut egui::Ui, app: &mut App) {
    ui.add(egui::Label::new(
        RichText::new("A template is a team in one small file: its agents' names, jobs and instructions, the rooms they share and the workflows they run. No chats, memories, folders or keys go in it. Agents you add from a template start at Ask first.")
            .color(FOG())
            .size(crate::theme::ts(12.0)),
    ).wrap());
    ui.add_space(10.0);
    section_label(ui, "save a team");
    let (mut picked, mut name, mut look) = TEAM.with(|t| t.borrow().clone());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        let agents: Vec<(u64, String)> = app.agents.iter().filter(|a| !a.archived).map(|a| (a.id, a.name.clone())).collect();
        for (id, n) in agents {
            let on = picked.contains(&id);
            if chip_click(ui, None, &n, AMBER(), on) {
                if on { picked.retain(|x| *x != id) } else { picked.push(id) }
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        add_named_text(ui, egui::TextEdit::singleline(&mut name).hint_text("Name the team").desired_width(220.0), "Template name");
        let ok = !picked.is_empty() && !name.trim().is_empty();
        if action(ui, Icon::Download, "Save template\u{2026}", AMBER(), ok && !crate::demo_only()).clicked() {
            let t = app.make_template(name.trim(), &picked);
            let file = format!("{}.rookery-template.json", name.trim().replace(['/', ':'], "-"));
            if let Some(p) = rfd::FileDialog::new().set_title("Save the template").set_file_name(&file).save_file() {
                match std::fs::write(&p, crate::templates::to_json(&t)) {
                    Ok(()) => app.say(format!("Saved {} agents, {} rooms, {} workflows", t.agents.len(), t.rooms.len(), t.workflows.len())),
                    Err(e) => app.say(format!("Couldn't save it: {e}")),
                }
            }
        }
    });
    ui.add_space(12.0);
    section_label(ui, "add a team");
    if action(ui, Icon::Paperclip, "Open a template\u{2026}", IRIS(), !crate::demo_only()).clicked() {
        if let Some(p) = rfd::FileDialog::new().set_title("Open a Rookery template").add_filter("Rookery template", &["json"]).pick_file() {
            match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| crate::templates::from_json(&s).map(|t| (t, s))) {
                Ok((t, raw)) => {
                    let check = crate::skillscan::scan_json(&serde_json::from_str(&raw).unwrap_or_default());
                    look = Some((p.file_name().unwrap_or_default().to_string_lossy().to_string(), t, check));
                }
                Err(e) => app.say(e),
            }
        }
    }
    let mut close = false;
    if let Some((file, t, check)) = &look {
        ui.add_space(6.0);
        card_frame(BG_PANEL()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(&t.name).color(CREAM()).size(crate::theme::ts(14.0)).strong());
            ui.label(RichText::new(format!("{file} \u{00b7} {} agents \u{00b7} {} rooms \u{00b7} {} workflows", t.agents.len(), t.rooms.len(), t.workflows.len())).color(DIM()).size(crate::theme::ts(11.5)));
            for a in &t.agents {
                ui.label(RichText::new(format!("{} \u{2014} {}", a.name, a.role)).color(FOG()).size(crate::theme::ts(12.0)));
            }
            ui.add_space(6.0);
            safety_panel(ui, check);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let label = if check.verdict == crate::skillscan::Verdict::LookFirst { "Add anyway" } else { "Add this team" };
                if action(ui, Icon::Check, label, AMBER(), check.verdict != crate::skillscan::Verdict::DontAdd).clicked() {
                    match app.add_template(t) {
                        Ok(n) => app.say(format!("Added {} agents, {} rooms, {} workflows, all at Ask first", n.agents, n.rooms, n.workflows)),
                        Err(e) => app.say(e),
                    }
                    close = true;
                }
                if quiet(ui, "Cancel").clicked() {
                    close = true;
                }
            });
        });
    }
    if close {
        look = None;
    }
    TEAM.with(|t| *t.borrow_mut() = (picked, name, look));
}

fn new_skill_card(ui: &mut egui::Ui, app: &mut App) {
    let mut close = false;
    let mut save = false;
    card_frame_stroked(BG_CARD(), BG_LINE()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let Some(f) = app.skill_form.as_mut() else { return };
        ui.label(RichText::new("New skill").color(CREAM()).size(crate::theme::ts(15.0)).family(crate::theme::strong_family()).strong());
        ui.add_space(4.0);
        crate::creator::inline_field(ui, "Name", &mut f.name, f32::INFINITY);
        crate::creator::inline_field(ui, "When to use it", &mut f.description, f32::INFINITY);
        ui.label(
            RichText::new("One sentence. The engine reads it to decide when the skill applies, e.g. \u{201c}Use when writing release notes from merged PRs.\u{201d}")
                .color(DIM())
                .size(crate::theme::ts(11.0)),
        );
        ui.add_space(4.0);
        ui.label(RichText::new("Instructions").color(DIM()).size(crate::theme::ts(11.5)));
        egui::Frame::none().fill(BG_DEEP()).rounding(R_INNER).inner_margin(egui::Margin::same(8.0)).show(ui, |ui| {
            crate::widgets::add_named_text(ui, 
                egui::TextEdit::multiline(&mut f.body)
                    .desired_rows(8)
                    .desired_width(f32::INFINITY)
                    .frame(false)
                    .hint_text("Steps, rules and examples, in plain Markdown.")
                    .font(crate::theme::text_font(12.5)), "Instructions");
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Give it to").color(DIM()).size(crate::theme::ts(11.5)));
            switch(ui, &mut f.claude, CORAL(), "Give it to Claude");
            ui.label(RichText::new("Claude").color(FOG()).size(crate::theme::ts(11.5)));
            switch(ui, &mut f.codex, BLUE(), "Give it to Codex");
            ui.label(RichText::new("Codex").color(FOG()).size(crate::theme::ts(11.5)));
        });
        if !f.error.is_empty() {
            ui.label(RichText::new(&f.error).color(CORAL()).size(crate::theme::ts(11.5)));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if action(ui, Icon::Check, "Save skill", AMBER(), true).clicked() {
                save = true;
            }
            if quiet(ui, "cancel").clicked() {
                close = true;
            }
        });
    });
    if save {
        if let Some(f) = app.skill_form.clone() {
            match crate::skills::create(&f.name, &f.description, &f.body, &homes_of(&f)) {
                Ok(slug) => {
                    app.say(format!("Saved skill {slug}"));
                    app.skill_form = None;
                    rescan(app);
                }
                Err(e) => {
                    if let Some(form) = app.skill_form.as_mut() {
                        form.error = e;
                    }
                }
            }
        }
    }
    if close {
        app.skill_form = None;
    }
}

fn reveal(dir: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(dir).spawn();
    #[cfg(not(target_os = "macos"))]
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

/// Every file shared in a room, room by room.
fn shared_files(ui: &mut egui::Ui, app: &mut App) {
    let rooms: Vec<(usize, String, Vec<crate::model::Attachment>)> = (0..app.channels.len())
        .filter(|ci| !app.channels[*ci].archived)
        .map(|ci| (ci, app.channels[ci].name.clone(), app.room_files(ci).into_iter().map(|f| f.3).collect::<Vec<_>>()))
        .filter(|(_, _, f)| !f.is_empty())
        .collect();
    let n: usize = rooms.iter().map(|r| r.2.len()).sum();
    ui.label(RichText::new(format!("{n} shared file{}", if n == 1 { "" } else { "s" })).color(CREAM()).size(crate::theme::ts(26.0)).family(crate::theme::strong_family()));
    ui.label(RichText::new("What was shared in the rooms. They stay on this Mac.").color(FOG()).size(crate::theme::ts(14.0)));
    ui.add_space(10.0);
    if rooms.is_empty() {
        empty_state(ui, "Nothing shared yet. Drop a file on a room, or use the paperclip by its message box.");
        return;
    }
    for (ci, name, files) in rooms {
        ui.add_space(6.0);
        section_label(ui, &name);
        crate::roomfiles::cards(ui, &files, 9_000 + ci as u64);
        ui.add_space(6.0);
    }
}

/// One skill: its name, who can use it, one line of what it does, and a
/// "..." with Show in Finder, Give to the other engine, and Remove.
fn skill_row(ui: &mut egui::Ui, app: &mut App, s: &crate::skills::Skill) {
    let top = ui.cursor().top();
    ui.painter().hline(ui.max_rect().x_range(), top, egui::Stroke::new(1.0_f32, BG_CARD_HI()));
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width() - 40.0, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&s.name).color(CREAM()).size(crate::theme::ts(14.0)).family(crate::theme::strong_family()));
                let who = s.homes.iter().map(|(h, _)| h.label()).collect::<Vec<_>>().join(" and ");
                ui.label(RichText::new(who).color(FOG()).size(crate::theme::ts(12.0)));
                // its safety check, when it found something
                let check = s.homes.first().and_then(|(_, d)| app.skill_checks.get(&d.display().to_string())).map(|(_, r)| r.clone());
                if let Some(r) = check.filter(|r| r.verdict != crate::skillscan::Verdict::Fine) {
                    // it's already here, so not "don't add": what to look at,
                    // as a link the same height as the words beside it
                    let tint = if r.verdict == crate::skillscan::Verdict::DontAdd { CORAL() } else { AMBER() };
                    let n = r.findings.iter().map(|f| (&f.place, &f.quote)).collect::<std::collections::HashSet<_>>().len();
                    let words = format!("Look at this: {n} risky line{}", if n == 1 { "" } else { "s" });
                    let link = ui.add(egui::Label::new(RichText::new(&words).color(tint).size(crate::theme::ts(12.0)).underline()).sense(egui::Sense::click()));
                    crate::widgets::named(ui, &link, egui::WidgetType::Button, &format!("{words} in {}", s.name), None);
                    if link.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        app.scan_review = Some(crate::model::ScanReview { title: s.name.clone(), report: r, adding: None });
                    }
                }
            });
            let d = ui.add(egui::Label::new(RichText::new(&s.description).color(FOG()).size(crate::theme::ts(12.0))).truncate());
            if d.hovered() {
                d.on_hover_text(&s.description);
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if app.confirm_trash.as_deref() == Some(s.slug.as_str()) {
                if quiet(ui, "keep").clicked() {
                    app.confirm_trash = None;
                }
                if action(ui, Icon::Cross, "Move to Trash", CORAL(), true).clicked() {
                    match crate::skills::trash(s) {
                        Ok(()) => app.say(format!("Moved {} to the Trash", s.name)),
                        Err(e) => app.say(e),
                    }
                    app.confirm_trash = None;
                    rescan(app);
                }
                return;
            }
            let more = crate::icons::icon_button(ui, Icon::More, FOG(), 28.0, &format!("More for {}", s.name));
            let menu = ui.make_persistent_id(("skill_more", &s.slug));
            if more.clicked() {
                ui.memory_mut(|m| m.toggle_popup(menu));
            }
            egui::popup::popup_below_widget(ui, menu, &more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                ui.set_min_width(200.0);
                if crate::shell::menu_item(ui, Icon::Archive, "Show in Finder", CREAM()) {
                    if let Some((_, dir)) = s.homes.first() {
                        reveal(dir);
                    }
                }
                if s.homes.len() == 1 {
                    let to = if s.homes[0].0 == SkillHome::Claude { SkillHome::Codex } else { SkillHome::Claude };
                    if crate::shell::menu_item(ui, Icon::Plus, &format!("Give to {}", to.label()), CREAM()) {
                        match crate::skills::share(s, to) {
                            Ok(()) => app.say(format!("{} agents can use {} now", to.label(), s.name)),
                            Err(e) => app.say(e),
                        }
                        rescan(app);
                    }
                }
                if crate::shell::menu_item(ui, Icon::Viewfinder, "Safety check", CREAM()) {
                    if let Some((_, dir)) = s.homes.first() {
                        let report = crate::skillscan::scan_dir(dir);
                        app.skill_checks.insert(dir.display().to_string(), (crate::skillscan::fingerprint(dir), report.clone()));
                        app.scan_review = Some(crate::model::ScanReview { title: s.name.clone(), report, adding: None });
                    }
                }
                if crate::shell::menu_item(ui, Icon::Cross, "Remove\u{2026}", CORAL()) {
                    app.confirm_trash = Some(s.slug.clone());
                }
            });
        });
    });
    ui.add_space(10.0);
}

/// A Library page's title under the shelf: a big word, one plain line, and
/// the long explanation behind a "?".
pub(crate) fn shelf_title(ui: &mut egui::Ui, title: &str, lead: &str, more: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).color(CREAM()).size(crate::theme::ts(26.0)).family(crate::theme::strong_family()));
        if !more.is_empty() {
            help_dot(ui, more);
        }
    });
    ui.label(RichText::new(lead).color(FOG()).size(crate::theme::ts(15.0)));
    ui.add_space(12.0);
}
