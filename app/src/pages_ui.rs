//! Drawing live pages: Library's Pages place, one page, and the small
//! pinned lists on an agent's page, a room and Home.
//!
//! The house's rules hold here: ink and hairlines, no boxes in boxes, one
//! "go" colour kept for focus and links. Figures are set big, in ink, with
//! where they came from under them. Charts use the ink family and shapes as
//! well as colour (a circle, a square, a triangle...), carry their own
//! labels, read out as a sentence to VoiceOver, and open as a table.

use std::collections::{HashMap, HashSet};

use egui::{Align2, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::icons::Icon;
use crate::model::App;
use crate::pages::{Action, Block, Chart, Freshness, Kind, Page, Pin, Series};
use crate::theme::*;
use crate::widgets::*;

#[derive(Default)]
struct View {
    edit: bool,
    versions: bool,
    /// A button whose plan is on show: (page, block).
    confirm: Option<(u64, u64)>,
    /// A comment being written: (page, block, words).
    comment: Option<(u64, u64, String)>,
    as_table: HashSet<(u64, u64)>,
    /// The last value seen for each number, and when it last changed.
    seen: HashMap<(u64, u64), (Option<f64>, f64)>,
    /// New page: what to track, and who makes it.
    new_page: Option<(String, Option<u64>)>,
    delete: Option<u64>,
}

thread_local! {
    static VIEW: std::cell::RefCell<View> = std::cell::RefCell::new(View::default());
    /// Drawing a page for paper: no buttons, no comment marks, every row.
    static PRINT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The page open in Library (None: the list).
    pub static OPEN: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// Open a page in Library.
pub fn open(app: &mut App, page: u64) {
    app.tab = crate::model::Tab_::Library;
    crate::library::PAGE.with(|c| c.set(5));
    OPEN.with(|o| o.set(Some(page)));
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.edit = false;
        v.versions = false;
        v.confirm = None;
        v.comment = None;
    });
    // values a few minutes old are read again (cheap: no model run)
    if let Some(p) = app.pages.iter().find(|p| p.id == page) {
        let now = crate::routines::now();
        if p.blocks.iter().any(|b| b.source.is_some() && now - b.data.at > 300) {
            let _ = app.refresh_page(page, false);
        }
    }
}

fn printing() -> bool {
    PRINT.with(|p| p.get())
}

/// The page as it goes on paper or into a picture: its title, who keeps it,
/// the example note, and every part (buttons left out), all rows shown.
pub fn print_body(ui: &mut egui::Ui, app: &mut App, id: u64) {
    let Some(p) = app.pages.iter().find(|p| p.id == id).cloned() else { return };
    PRINT.with(|f| f.set(true));
    let now = crate::routines::now();
    let every = app.page_every(id);
    ui.add(egui::Label::new(RichText::new(&p.title).color(CREAM()).size(ts(28.0)).family(strong_family())).wrap());
    let who = p.agent_id.and_then(|a| app.agent_by_id(a)).map(|a| format!("Kept by {}", a.name)).unwrap_or_else(|| "Yours".into());
    let saved = crate::routines::label(now, now);
    fog_line(ui, &format!("{who} \u{00b7} saved from Rookery {saved}"));
    if p.example {
        ui.add_space(4.0);
        example_note(ui);
    }
    ui.add_space(12.0);
    ui.painter().hline(ui.available_rect_before_wrap().x_range(), ui.cursor().top(), Stroke::new(1.0_f32, BG_LINE()));
    ui.add_space(14.0);
    let max_w = ui.available_width();
    let blocks: Vec<Block> = p.blocks.iter().filter(|b| !matches!(b.kind, Kind::Button { .. })).cloned().collect();
    let mut k = 0;
    while k < blocks.len() {
        if matches!(blocks[k].kind, Kind::Number { .. }) {
            let start = k;
            while k < blocks.len() && matches!(blocks[k].kind, Kind::Number { .. }) {
                k += 1;
            }
            figures(ui, app, &p, &blocks[start..k], every, now, max_w);
        } else {
            block(ui, app, &p, &blocks[k], every, now, false, k);
            k += 1;
        }
        ui.add_space(18.0);
    }
    PRINT.with(|f| f.set(false));
}

fn motion_ok(app: &App) -> bool {
    !app.calm && !mac_reduces_motion()
}

/// The series' marks: ink first, then the house's status colours, each
/// with its own shape so colour is never the only difference.
fn series_colour(k: usize) -> Color32 {
    match k % 5 {
        0 => CREAM(),
        1 => BLUE(),
        2 => LAUREL(),
        3 => CLAY(),
        _ => FOG(),
    }
}

const SHAPES: [&str; 5] = ["circle", "square", "triangle", "diamond", "cross"];

fn mark(p: &egui::Painter, c: Pos2, k: usize, r: f32, col: Color32) {
    match k % 5 {
        0 => {
            p.circle_filled(c, r, col);
        }
        1 => {
            p.rect_filled(Rect::from_center_size(c, Vec2::splat(r * 1.8)), 1.0, col);
        }
        2 => {
            p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(0.0, -r * 1.2), c + Vec2::new(r * 1.1, r * 0.9), c + Vec2::new(-r * 1.1, r * 0.9)], col, Stroke::NONE));
        }
        3 => {
            p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(0.0, -r * 1.3), c + Vec2::new(r * 1.1, 0.0), c + Vec2::new(0.0, r * 1.3), c + Vec2::new(-r * 1.1, 0.0)], col, Stroke::NONE));
        }
        _ => {
            let s = Stroke::new(2.0_f32, col);
            p.line_segment([c + Vec2::new(-r, -r), c + Vec2::new(r, r)], s);
            p.line_segment([c + Vec2::new(-r, r), c + Vec2::new(r, -r)], s);
        }
    }
}

/// Hatching over a filled part, for the second series on: bars differ by
/// pattern too.
fn hatch(p: &egui::Painter, r: Rect, k: usize) {
    if k == 0 || r.width() < 3.0 || r.height() < 3.0 {
        return;
    }
    let col = BG_PANEL().gamma_multiply(0.55);
    let step = if k % 2 == 1 { 6.0 } else { 4.0 };
    let p = p.with_clip_rect(r);
    let mut x = r.left() - r.height();
    while x < r.right() {
        if k % 2 == 1 {
            p.line_segment([Pos2::new(x, r.bottom()), Pos2::new(x + r.height(), r.top())], Stroke::new(1.2_f32, col));
        } else {
            p.line_segment([Pos2::new(x + r.height() / 2.0, r.top()), Pos2::new(x + r.height() / 2.0, r.bottom())], Stroke::new(1.0_f32, col));
        }
        x += step;
    }
}

fn fog_line(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(FOG()).size(ts(13.0))).wrap());
}

fn small_title(ui: &mut egui::Ui, text: &str) {
    if !text.is_empty() {
        ui.add(egui::Label::new(RichText::new(text).color(CREAM()).size(ts(16.0)).family(strong_family())).wrap());
    }
}

/// The line under a block that says where its values came from and when:
/// fresh in fog, old or failed in coral words (not colour alone: they say
/// "Old" or "No data").
fn freshness_line(ui: &mut egui::Ui, f: &Freshness) {
    match f {
        Freshness::None => {}
        Freshness::Fresh(t) => fog_line(ui, t),
        Freshness::Old(t) | Freshness::Failed(t) | Freshness::Missing(t) => {
            ui.add(egui::Label::new(RichText::new(t).color(CORAL()).size(ts(13.0))).wrap());
        }
    }
}

// ------------------------------------------------------------------ Library: the list

pub fn screen(ui: &mut egui::Ui, app: &mut App) {
    let open_id = OPEN.with(|o| o.get());
    match open_id.filter(|id| app.pages.iter().any(|p| p.id == *id)) {
        Some(id) => page_screen(ui, app, id),
        None => {
            OPEN.with(|o| o.set(None));
            list_screen(ui, app);
        }
    }
}

fn list_screen(ui: &mut egui::Ui, app: &mut App) {
    crate::library::shelf_title(
        ui,
        "Pages",
        "Live pages your agents keep: figures, tables and charts that stay up to date.",
        "Ask an agent in chat (\u{201c}make me a page that tracks orders\u{201d}) or press New page. An agent writes a description, never code: Rookery checks it and draws it. Figures that come from a table, an add-on or Rookery's own records refresh with no model run. Nothing is published to the web.",
    );
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let can = app.agents.iter().any(|a| !a.archived);
        if action(ui, Icon::Plus, "New page", CREAM(), can).clicked() {
            VIEW.with(|v| v.borrow_mut().new_page = Some((String::new(), app.agents.iter().find(|a| !a.archived && a.provider.is_real()).or(app.agents.first()).map(|a| a.id))));
        }
        if action(ui, Icon::Upload, "Import a page\u{2026}", CREAM(), !crate::demo_only()).clicked() {
            if let Some(path) = rfd::FileDialog::new().set_title("Pick a page file").add_filter("Rookery page", &["rookerypage", "json"]).pick_file() {
                let r = std::fs::read_to_string(&path).map_err(|_| "That file couldn't be read.".to_string()).and_then(|t| crate::pages::import(app, &t));
                match r {
                    Ok(id) => {
                        app.say("Page imported");
                        open(app, id);
                    }
                    Err(e) => app.say(e),
                }
            }
        }
    });
    ui.add_space(6.0);
    let new = VIEW.with(|v| v.borrow().new_page.clone());
    if let Some((what, who)) = new {
        new_page_form(ui, app, what, who);
    }
    ui.add_space(8.0);
    if app.pages.is_empty() {
        ui.add_space(6.0);
        fog_line(ui, "No pages yet. Start from one of these, or ask an agent for one.");
    }
    let ids: Vec<u64> = app.pages.iter().rev().map(|p| p.id).collect();
    for id in ids {
        page_row(ui, app, id);
    }
    ui.add_space(18.0);
    small_title(ui, "Starters");
    fog_line(ui, "Ready-made pages to keep or change. The first two hold made-up example figures, and say so; the third is built from your own records.");
    ui.add_space(6.0);
    for (k, (name, about)) in crate::pages::STARTERS.iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            if link(ui, &format!("Add \u{201c}{name}\u{201d}")).clicked() {
                let id = crate::pages::add_starter(app, k);
                open(app, id);
            }
            ui.label(RichText::new(*about).color(FOG()).size(ts(13.0)));
        });
        ui.add_space(4.0);
    }
}

fn new_page_form(ui: &mut egui::Ui, app: &mut App, mut what: String, mut who: Option<u64>) {
    ui.add_space(6.0);
    small_title(ui, "What should the page track?");
    let edit = egui::TextEdit::multiline(&mut what).desired_rows(2).desired_width(ui.available_width().min(560.0)).hint_text("Orders this week, and which products sell best").font(text_font(14.0));
    add_named_text(ui, edit, "What the page should track");
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Made by").color(FOG()).size(ts(14.0)));
        for a in app.agents.iter().filter(|a| !a.archived) {
            if chip_click(ui, None, &a.name, CREAM(), who == Some(a.id)) {
                who = Some(a.id);
            }
        }
    });
    ui.add_space(6.0);
    let mut close = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let ok = !what.trim().is_empty() && who.is_some();
        if crate::creator::primary_button(ui, "Ask for it", ok).clicked() {
            if let Some(a) = who {
                let task = format!("Make me a live page with page_make: {}\n\nUse sources (a table, an add-on, Rookery's records) where you can, so it stays fresh with no model run. Where you write values yourself, use null for anything you don't know: never guess.", what.trim());
                match app.enqueue_task(a, &task, "You \u{00b7} New page") {
                    Ok(_) => app.say(format!("Asked {} for the page", app.agent_by_id(a).map(|a| a.name.clone()).unwrap_or_default())),
                    Err(e) => app.say(e),
                }
                close = true;
            }
        }
        if quiet(ui, "Cancel").clicked() {
            close = true;
        }
    });
    VIEW.with(|v| v.borrow_mut().new_page = if close { None } else { Some((what, who)) });
}

/// One page in the list: its title, who keeps it and how fresh, and its
/// first figure set large at the end of the row.
fn page_row(ui: &mut egui::Ui, app: &mut App, id: u64) {
    let Some(p) = app.pages.iter().find(|p| p.id == id).cloned() else { return };
    let now = crate::routines::now();
    let who = p.agent_id.and_then(|a| app.agent_by_id(a)).map(|a| a.name.clone()).unwrap_or_else(|| "You".into());
    let every = app.page_routine(id).filter(|r| r.enabled).map(|r| r.when.label().to_lowercase());
    let newest = p.blocks.iter().map(|b| b.data.at).max().unwrap_or(0);
    let mut line = vec![who];
    if p.example {
        line.push("example figures".into());
    }
    if newest > 0 {
        line.push(format!("updated {}", crate::pages::ago(newest, now)));
    }
    if let Some(e) = every {
        line.push(format!("refreshes {e}"));
    }
    let failed = p.blocks.iter().any(|b| b.data.failed.is_some());
    let figure = p.blocks.iter().find_map(|b| match &b.kind {
        Kind::Number { label, unit, value } => Some((label.clone(), value.map(|v| crate::pages::fmt_number(v, unit)).unwrap_or_else(|| "\u{2014}".into()))),
        _ => None,
    });
    let w = ui.available_width();
    let top = ui.cursor().top();
    let resp = ui.allocate_ui(Vec2::new(w, 0.0), |ui| {
        ui.add_space(10.0);
        let fig_w = ts(15.0) * 11.0;
        let text_w = (w - fig_w - 24.0).max(200.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            ui.allocate_ui_with_layout(Vec2::new(text_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(text_w);
                ui.add(egui::Label::new(RichText::new(&p.title).color(CREAM()).size(ts(17.0)).family(strong_family())).wrap());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.label(RichText::new(line.join(" \u{00b7} ")).color(FOG()).size(ts(13.5)));
                    if failed {
                        ui.label(RichText::new(" \u{00b7} some figures are old").color(CORAL()).size(ts(13.5)));
                    }
                });
            });
            if let Some((label, v)) = &figure {
                ui.allocate_ui_with_layout(Vec2::new(fig_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new(v).color(CREAM()).size(ts(24.0)).family(strong_family()));
                    ui.add(egui::Label::new(RichText::new(label).color(FOG()).size(ts(13.0))).truncate());
                });
            }
        });
        ui.add_space(10.0);
    });
    let r = Rect::from_min_max(Pos2::new(resp.response.rect.left(), top), resp.response.rect.max);
    let click = ui.interact(r, ui.id().with(("page_row", id)), Sense::click());
    if click.hovered() || click.has_focus() {
        ui.painter().rect_filled(r.expand2(Vec2::new(6.0, 0.0)), 10.0, BG_CARD_HI().gamma_multiply(0.6));
    }
    named(ui, &click, egui::WidgetType::Button, &format!("Open page {}. {}", p.title, line.join(", ")), None);
    if click.clicked() {
        open(app, id);
    }
    ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, BG_LINE()));
}

// ------------------------------------------------------------------ one page

fn page_screen(ui: &mut egui::Ui, app: &mut App, id: u64) {
    let Some(pi) = app.page_index(id) else { return };
    let now = crate::routines::now();
    let (edit, show_versions) = VIEW.with(|v| (v.borrow().edit, v.borrow().versions));
    if quiet(ui, "\u{2039} All pages").clicked() {
        OPEN.with(|o| o.set(None));
        return;
    }
    ui.add_space(8.0);
    // the title, then one line: who keeps it, how fresh, how often
    if edit {
        let mut t = app.pages[pi].title.clone();
        let r = add_named_text(ui, egui::TextEdit::singleline(&mut t).font(heading_font(24.0)).desired_width(ui.available_width().min(640.0)), "Page title");
        if r.changed() && !t.trim().is_empty() {
            app.pages[pi].title = t.chars().take(crate::pages::MAX_TITLE).collect();
        }
    } else {
        ui.add(egui::Label::new(RichText::new(&app.pages[pi].title).color(CREAM()).size(ts(28.0)).family(strong_family())).wrap());
    }
    let p = app.pages[pi].clone();
    let who = p.agent_id.and_then(|a| app.agent_by_id(a)).map(|a| a.name.clone());
    let every = app.page_every(id);
    let mut line = vec![match &who {
        Some(n) => format!("Kept by {n}"),
        None => "Yours".into(),
    }];
    match app.page_routine(id).filter(|r| r.enabled) {
        Some(r) => line.push(format!("refreshes {}", r.when.label().to_lowercase())),
        None => line.push("refreshes when you open it".into()),
    }
    if !p.pins.is_empty() {
        let pins: Vec<String> = p.pins.iter().map(|pin| match pin {
            Pin::House => "Home".to_string(),
            Pin::Agent(a) => app.agent_by_id(*a).map(|a| format!("{}'s page", a.name)).unwrap_or_default(),
            Pin::Room(r) => app.channels.iter().find(|c| c.id == *r).map(|c| format!("# {}", c.name.trim_start_matches('#').trim())).unwrap_or_default(),
        }).collect();
        line.push(format!("pinned to {}", pins.join(", ")));
    }
    fog_line(ui, &line.join(" \u{00b7} "));
    if p.example {
        ui.add_space(4.0);
        example_note(ui);
    }
    if p.outside {
        ui.add_space(4.0);
        fog_line(ui, "Built after its agent read outside text (mail, files or the web), so each of its buttons checks with you every time.");
    }
    ui.add_space(10.0);
    toolbar(ui, app, id, edit);
    ui.add_space(12.0);
    ui.painter().hline(ui.available_rect_before_wrap().x_range(), ui.cursor().top(), Stroke::new(1.0_f32, BG_LINE()));
    ui.add_space(14.0);
    if show_versions {
        versions(ui, app, id);
        ui.add_space(14.0);
    }
    // the blocks; numbers side by side, everything else full width
    let max_w = ui.available_width().min(960.0);
    let blocks = p.blocks.clone();
    let mut k = 0;
    while k < blocks.len() {
        if matches!(blocks[k].kind, Kind::Number { .. }) && !edit {
            let start = k;
            while k < blocks.len() && matches!(blocks[k].kind, Kind::Number { .. }) {
                k += 1;
            }
            figures(ui, app, &p, &blocks[start..k], every, now, max_w);
        } else {
            ui.allocate_ui(Vec2::new(max_w, 0.0), |ui| {
                ui.set_max_width(max_w);
                block(ui, app, &p, &blocks[k], every, now, edit, k);
            });
            k += 1;
        }
        ui.add_space(18.0);
    }
    if edit {
        add_block_row(ui, app, id);
    }
}

fn example_note(ui: &mut egui::Ui) {
    let text = "Example figures: made up to show the page. Change them, or ask its agent to fill in real ones.";
    let g = ui.painter().layout(text.to_string(), text_font(13.0), CREAM(), ui.available_width() - 28.0);
    let (r, resp) = ui.allocate_exact_size(g.size() + Vec2::new(28.0, 12.0), Sense::hover());
    ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0_f32, FOG()));
    ui.painter().circle_filled(Pos2::new(r.left() + 12.0, r.center().y), 3.5, FOG());
    ui.painter().galley(Pos2::new(r.left() + 22.0, r.top() + 6.0), g, CREAM());
    name_only(ui, &resp, text);
}

fn toolbar(ui: &mut egui::Ui, app: &mut App, id: u64, edit: bool) {
    let live = !crate::demo_only();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        if action(ui, Icon::Restore, "Refresh", CREAM(), true).clicked() {
            match app.refresh_page(id, false) {
                Ok(w) => app.say(format!("Page {w}")),
                Err(e) => app.say(e),
            }
        }
        let every = app.page_routine(id).filter(|r| r.enabled).map(|r| r.when.label()).unwrap_or_else(|| "Keep fresh".into());
        action_menu(ui, &every, CREAM(), |ui| {
            use crate::routines::{Repeat, When};
            let opts: [(&str, Option<When>); 5] = [
                ("Every 15 minutes", Some(When { repeat: Repeat::EveryMinutes(15), hour: 0, minute: 0 })),
                ("Every hour", Some(When { repeat: Repeat::Hourly, hour: 0, minute: 0 })),
                ("Each morning at 8", Some(When { repeat: Repeat::Daily, hour: 8, minute: 0 })),
                ("Weekdays at 8", Some(When { repeat: Repeat::Weekdays, hour: 8, minute: 0 })),
                ("Only when I open it", None),
            ];
            for (label, w) in opts {
                if ui.button(RichText::new(label).size(ts(14.0))).clicked() {
                    app.set_page_refresh(id, w);
                    ui.close_menu();
                }
            }
            if let Some(pi) = app.page_index(id) {
                if app.pages[pi].has_written_data() && app.pages[pi].agent_id.is_some() {
                    ui.separator();
                    let mut ask = app.pages[pi].ask_agent;
                    let r = ui.checkbox(&mut ask, RichText::new("Also ask its agent to update the figures it wrote (a model run each time)").size(ts(13.5)));
                    if r.changed() {
                        app.pages[pi].ask_agent = ask;
                    }
                }
            }
        });
        action_menu(ui, "Pin to\u{2026}", CREAM(), |ui| {
            let Some(pi) = app.page_index(id) else { return };
            let p = app.pages[pi].clone();
            let toggle = |app: &mut App, pin: Pin, label: &str, ui: &mut egui::Ui| {
                let on = p.pins.contains(&pin);
                let mut v = on;
                if ui.checkbox(&mut v, RichText::new(label).size(ts(14.0))).changed() {
                    if v {
                        if let Err(e) = app.pin_page(id, pin) {
                            app.say(e);
                        }
                    } else if let Some(pi) = app.page_index(id) {
                        app.pages[pi].pins.retain(|x| *x != pin);
                    }
                }
            };
            toggle(app, Pin::House, "Home", ui);
            if let Some(a) = p.agent_id {
                let n = app.agent_by_id(a).map(|a| a.name.clone()).unwrap_or_default();
                toggle(app, Pin::Agent(a), &format!("{n}'s page"), ui);
            }
            let rooms: Vec<(u64, String)> = app.channels.iter().filter(|c| !c.archived).map(|c| (c.id, c.name.clone())).collect();
            for (r, n) in rooms {
                toggle(app, Pin::Room(r), &format!("# {}", n.trim_start_matches('#').trim()), ui);
            }
        });
        if action(ui, if edit { Icon::Check } else { Icon::Quill }, if edit { "Done" } else { "Edit" }, CREAM(), true).clicked() {
            if edit {
                app.page_edited(id, "You edited the page");
            }
            VIEW.with(|v| v.borrow_mut().edit = !edit);
        }
        action_menu(ui, "\u{2026}", CREAM(), |ui| {
            if ui.button(RichText::new("Versions").size(ts(14.0))).clicked() {
                VIEW.with(|v| {
                    let mut v = v.borrow_mut();
                    v.versions = !v.versions;
                });
                ui.close_menu();
            }
            if ui.add_enabled(live, egui::Button::new(RichText::new("Save as picture").size(ts(14.0)))).clicked() {
                let said = crate::pagepic::save(app, id, false);
                app.say(said);
                ui.close_menu();
            }
            if ui.add_enabled(live, egui::Button::new(RichText::new("Save as PDF").size(ts(14.0)))).clicked() {
                let said = crate::pagepic::save(app, id, true);
                app.say(said);
                ui.close_menu();
            }
            if ui.add_enabled(live, egui::Button::new(RichText::new("Export the page\u{2026}").size(ts(14.0)))).clicked() {
                if let Some(p) = app.pages.iter().find(|p| p.id == id) {
                    let text = crate::pages::export(app, p);
                    let stem = crate::export::file_stem(&p.title, "page");
                    if let Some(path) = rfd::FileDialog::new().set_title("Save the page").set_file_name(format!("{stem}.rookerypage")).save_file() {
                        app.say(match std::fs::write(&path, text) {
                            Ok(()) => "Page saved".to_string(),
                            Err(e) => format!("Couldn't save it: {e}"),
                        });
                    }
                }
                ui.close_menu();
            }
            ui.separator();
            if ui.button(RichText::new("Delete the page").color(CORAL()).size(ts(14.0))).clicked() {
                VIEW.with(|v| v.borrow_mut().delete = Some(id));
                ui.close_menu();
            }
        });
    });
    let del = VIEW.with(|v| v.borrow().delete);
    if del == Some(id) {
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Delete this page? Its refresh routine goes too. A backup keeps a copy.").color(CORAL()).size(ts(14.0)));
            if quiet(ui, "Delete").clicked() {
                app.set_page_refresh(id, None);
                app.pages.retain(|p| p.id != id);
                OPEN.with(|o| o.set(None));
                VIEW.with(|v| v.borrow_mut().delete = None);
                app.say("Page deleted");
            }
            if quiet(ui, "Keep it").clicked() {
                VIEW.with(|v| v.borrow_mut().delete = None);
            }
        });
    }
}

fn versions(ui: &mut egui::Ui, app: &mut App, id: u64) {
    let Some(p) = app.pages.iter().find(|p| p.id == id).cloned() else { return };
    small_title(ui, "Versions");
    let now = crate::routines::now();
    let last = p.versions.last().map(|v| v.n);
    for v in p.versions.iter().rev().take(12) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{} \u{00b7} {}", v.what, crate::pages::ago(v.when, now))).color(CREAM()).size(ts(14.0)));
            if Some(v.n) == last {
                ui.label(RichText::new("now").color(FOG()).size(ts(13.0)));
            } else if quiet(ui, &format!("Restore version {}", v.n)).clicked() {
                match app.restore_page(id, v.n) {
                    Ok(()) => app.say(format!("Restored version {}", v.n)),
                    Err(e) => app.say(e),
                }
            }
        });
    }
}

/// Figures side by side, split by hairlines; they wrap to the next line on
/// a narrow window rather than shrink.
#[allow(clippy::too_many_arguments)]
fn figures(ui: &mut egui::Ui, app: &mut App, p: &Page, blocks: &[Block], every: Option<i64>, now: i64, max_w: f32) {
    let cell_w = ts(15.0) * 12.5;
    let per_row = ((max_w + 24.0) / (cell_w + 24.0)).floor().max(1.0) as usize;
    let t = ui.input(|i| i.time);
    let motion = motion_ok(app);
    for row in blocks.chunks(per_row) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            for (k, b) in row.iter().enumerate() {
                let Kind::Number { label, unit, value } = &b.kind else { continue };
                // a figure that changed glows for a moment (not under Calm)
                let key = (p.id, b.id);
                let changed_at = VIEW.with(|v| {
                    let mut v = v.borrow_mut();
                    let e = v.seen.entry(key).or_insert((*value, -10.0));
                    if e.0 != *value {
                        *e = (*value, t);
                    }
                    e.1
                });
                let glow = if motion && !printing() { (1.0 - (t - changed_at) / 1.4).clamp(0.0, 1.0) as f32 } else { 0.0 };
                if glow > 0.0 {
                    ui.ctx().request_repaint();
                }
                let fr = crate::pages::freshness(b, every, now);
                let resp = ui.allocate_ui_with_layout(Vec2::new(cell_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(cell_w);
                    ui.add(egui::Label::new(RichText::new(label).color(FOG()).size(ts(14.0)).family(strong_family())).wrap());
                    let text = value.map(|v| crate::pages::fmt_number(v, unit)).unwrap_or_else(|| "\u{2014}".into());
                    let r = ui.label(RichText::new(&text).color(if value.is_some() { CREAM() } else { FOG() }).size(ts(36.0)).family(strong_family()));
                    if glow > 0.0 {
                        ui.painter().hline(r.rect.x_range(), r.rect.bottom() + 1.0, Stroke::new(3.0_f32, LAUREL().gamma_multiply(glow)));
                    }
                    if value.is_none() {
                        fog_line(ui, "No figure: nothing to show yet.");
                    }
                    // on an example page the note at the top says it once
                    if !(p.example && b.data.from == crate::pages::EXAMPLE) {
                        freshness_line(ui, &fr);
                    }
                    pending_request(ui, app, p, b);
                });
                let spoken = format!(
                    "{label}: {}. {}",
                    value.map(|v| crate::pages::fmt_number(v, unit)).unwrap_or_else(|| "no figure".into()),
                    match &fr {
                        Freshness::Fresh(t) | Freshness::Old(t) | Freshness::Failed(t) | Freshness::Missing(t) => t.clone(),
                        Freshness::None => String::new(),
                    }
                );
                let r = resp.response.rect;
                let hit = ui.interact(r, ui.id().with(("figure", p.id, b.id)), Sense::focusable_noninteractive());
                name_only(ui, &hit, &spoken);
                comment_mark(ui, app, p, b, r);
                if k + 1 < row.len() {
                    ui.painter().vline(r.right() + 12.0, r.y_range(), Stroke::new(1.0_f32, BG_LINE()));
                }
            }
        });
        comment_field(ui, app, p, blocks);
        ui.add_space(10.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn block(ui: &mut egui::Ui, app: &mut App, p: &Page, b: &Block, every: Option<i64>, now: i64, edit: bool, index: usize) {
    let every = if p.example && b.data.from == crate::pages::EXAMPLE { Some(-1) } else { every };
    if edit {
        edit_controls(ui, app, p.id, b, index);
    }
    let top = ui.cursor().top();
    match &b.kind {
        Kind::Heading { text } => {
            if edit {
                edit_text(ui, app, p.id, b.id, text, true);
            } else {
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(text).color(CREAM()).size(ts(21.0)).family(strong_family())).wrap());
            }
        }
        Kind::Text { text } => {
            if edit && b.source.is_none() {
                edit_text(ui, app, p.id, b.id, text, false);
            } else if text.is_empty() {
                fog_line(ui, "Nothing yet.");
            } else {
                ui.add(egui::Label::new(RichText::new(text).color(CREAM()).size(ts(15.5)).line_height(Some(ts(15.5) * 1.45))).wrap());
                if !printing() {
                    let r = quiet(ui, "Copy");
                    crate::widgets::name_only(ui, &r, "Copy this text");
                    if r.clicked() {
                        crate::widgets::copy_noted(ui.ctx(), text.clone(), r.rect.right_top());
                    }
                }
            }
            freshness_line(ui, &crate::pages::freshness(b, every, now));
        }
        Kind::Number { label, unit, value } => {
            // in Edit, a figure stands alone so its words can change
            if edit {
                let mut l = label.clone();
                if add_named_text(ui, egui::TextEdit::singleline(&mut l).font(text_font(14.0)), "Figure's label").changed() {
                    set_kind(app, p.id, b.id, |k| {
                        if let Kind::Number { label, .. } = k {
                            *label = l.chars().take(80).collect();
                        }
                    });
                }
            }
            if edit && b.source.is_none() {
                figure_field(ui, app, p.id, b, *value);
            } else {
                ui.label(RichText::new(value.map(|v| crate::pages::fmt_number(v, unit)).unwrap_or_else(|| "\u{2014}".into())).color(CREAM()).size(ts(30.0)).family(strong_family()));
                if edit {
                    fog_line(ui, "This figure is read from its source each time, so it can't be typed here.");
                }
            }
            freshness_line(ui, &crate::pages::freshness(b, every, now));
        }
        Kind::Table { title, columns, rows, more } => {
            if edit {
                edit_block_title(ui, app, p.id, b.id, title);
            } else {
                small_title(ui, title);
            }
            ui.add_space(4.0);
            table(ui, (p.id, b.id), columns, rows);
            let n = rows.len();
            let mut note = format!("{} row{}", crate::pages::fmt_number(n as f64, ""), if n == 1 { "" } else { "s" });
            if *more {
                note.push_str(&format!(": the first {}, there are more", crate::pages::fmt_number(crate::pages::MAX_TABLE_ROWS as f64, "")));
            }
            fog_line(ui, &note);
            freshness_line(ui, &crate::pages::freshness(b, every, now));
        }
        Kind::Chart { title, chart, unit, labels, series } => {
            if edit {
                edit_block_title(ui, app, p.id, b.id, title);
            }
            ui.horizontal_wrapped(|ui| {
                if !edit {
                    small_title(ui, title);
                }
                let key = (p.id, b.id);
                let as_t = VIEW.with(|v| v.borrow().as_table.contains(&key));
                if !printing() && quiet(ui, if as_t { "Show the chart" } else { "Show as a table" }).clicked() {
                    VIEW.with(|v| {
                        let mut v = v.borrow_mut();
                        if as_t {
                            v.as_table.remove(&key);
                        } else {
                            v.as_table.insert(key);
                        }
                    });
                }
            });
            ui.add_space(4.0);
            let as_t = VIEW.with(|v| v.borrow().as_table.contains(&(p.id, b.id)));
            if as_t {
                let mut cols = vec!["".to_string()];
                cols.extend(series.iter().map(|s| s.name.clone()));
                let rows: Vec<Vec<Option<String>>> = labels.iter().enumerate().map(|(i, l)| {
                    let mut r = vec![Some(l.clone())];
                    r.extend(series.iter().map(|s| s.values.get(i).copied().flatten().map(|v| crate::pages::fmt_number(v, unit))));
                    r
                }).collect();
                table(ui, (p.id, b.id), &cols, &rows);
            } else {
                draw_chart(ui, (p.id, b.id), title, *chart, unit, labels, series);
            }
            freshness_line(ui, &crate::pages::freshness(b, every, now));
        }
        Kind::Checklist { title, items } if edit => {
            edit_block_title(ui, app, p.id, b.id, title);
            ui.add_space(4.0);
            let mut remove = None;
            for (k, it) in items.iter().enumerate() {
                ui.horizontal(|ui| {
                    let mut done = it.done;
                    if check_box(ui, &mut done, &format!("{} done", it.text)) {
                        set_kind(app, p.id, b.id, |kind| {
                            if let Kind::Checklist { items, .. } = kind {
                                if let Some(x) = items.get_mut(k) {
                                    x.done = done;
                                }
                            }
                        });
                    }
                    let mut t = it.text.clone();
                    let w = (ui.available_width() - ts(14.0) * 6.0).clamp(160.0, 560.0);
                    let r = add_named_text(ui, egui::TextEdit::singleline(&mut t).font(text_font(15.0)).desired_width(w), &format!("Checklist item {}", k + 1));
                    if r.changed() {
                        if let Err(e) = crate::pages::edit_part(app, p.id, b.id, crate::pages::EditPart::CheckText(k, &t)) {
                            app.say(e);
                        }
                    }
                    if items.len() > 1 && quiet(ui, "Remove").clicked() {
                        remove = Some(k);
                    }
                });
            }
            if let Some(k) = remove {
                if let Err(e) = crate::pages::edit_part(app, p.id, b.id, crate::pages::EditPart::CheckRemove(k)) {
                    app.say(e);
                }
            }
            if items.len() < crate::pages::MAX_ITEMS && quiet(ui, "Add an item").clicked() {
                if let Err(e) = crate::pages::edit_part(app, p.id, b.id, crate::pages::EditPart::CheckAdd) {
                    app.say(e);
                }
            }
        }
        Kind::Checklist { title, items } => {
            small_title(ui, title);
            ui.add_space(4.0);
            let done = items.iter().filter(|i| i.done).count();
            for (k, it) in items.iter().enumerate() {
                let mut on = it.done;
                if check_row(ui, &mut on, &it.text, (p.id, b.id, k)) {
                    set_kind(app, p.id, b.id, |kind| {
                        if let Kind::Checklist { items, .. } = kind {
                            if let Some(x) = items.get_mut(k) {
                                x.done = on;
                            }
                        }
                    });
                }
            }
            fog_line(ui, &format!("{done} of {} done", items.len()));
        }
        Kind::Image { alt, png, w, h } => {
            image(ui, (p.id, b.id), png, *w, *h, alt);
            fog_line(ui, alt);
        }
        Kind::Button { label, action, tried } => button(ui, app, p, b.id, label, action, *tried),
    }
    if !edit {
        pending_request(ui, app, p, b);
        let r = Rect::from_min_max(Pos2::new(ui.min_rect().left(), top), Pos2::new(ui.min_rect().right(), ui.cursor().top()));
        comment_mark(ui, app, p, b, r);
        comment_field(ui, app, p, std::slice::from_ref(b));
    }
}

fn set_kind(app: &mut App, page: u64, block: u64, f: impl FnOnce(&mut Kind)) {
    if let Some(pi) = app.page_index(page) {
        if let Some(b) = app.pages[pi].blocks.iter_mut().find(|b| b.id == block) {
            f(&mut b.kind);
            app.pages[pi].changed = crate::routines::now();
        }
    }
}

/// In Edit: the title of a table, chart or checklist.
fn edit_block_title(ui: &mut egui::Ui, app: &mut App, page: u64, block: u64, title: &str) {
    let mut t = title.to_string();
    let r = add_named_text(ui, egui::TextEdit::singleline(&mut t).font(heading_font(16.0)).desired_width(ui.available_width().min(560.0)), "Title");
    if r.changed() {
        if let Err(e) = crate::pages::edit_part(app, page, block, crate::pages::EditPart::Title(&t)) {
            app.say(e);
        }
    }
}

/// In Edit: a typed figure. Empty is a gap, never a zero; words that aren't
/// a number are said plainly and change nothing.
fn figure_field(ui: &mut egui::Ui, app: &mut App, page: u64, b: &Block, value: Option<f64>) {
    let key = egui::Id::new(("page_figure_text", page, b.id));
    let mut text = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_else(|| value.map(|v| format!("{v}")).unwrap_or_default());
    let r = add_named_text(ui, egui::TextEdit::singleline(&mut text).font(heading_font(26.0)).desired_width(ts(15.0) * 10.0).hint_text("no figure"), "Figure");
    ui.data_mut(|d| d.insert_temp(key, text.clone()));
    let parsed = crate::pages::parse_number(&text);
    if !text.trim().is_empty() && parsed.is_none() {
        ui.add(egui::Label::new(RichText::new("That isn't a number, so the figure stays as it was.").color(CORAL()).size(ts(13.0))).wrap());
    } else if text.trim().is_empty() {
        fog_line(ui, "Left empty, it shows as no figure: never as 0.");
    }
    if r.changed() && (text.trim().is_empty() || parsed.is_some()) {
        let _ = crate::pages::edit_part(app, page, b.id, crate::pages::EditPart::Figure(&text));
    }
}

fn edit_text(ui: &mut egui::Ui, app: &mut App, page: u64, block: u64, text: &str, heading: bool) {
    let mut t = text.to_string();
    let w = ui.available_width();
    let r = if heading {
        add_named_text(ui, egui::TextEdit::singleline(&mut t).font(heading_font(19.0)).desired_width(w), "Heading")
    } else {
        add_named_text(ui, egui::TextEdit::multiline(&mut t).font(text_font(15.0)).desired_width(w).desired_rows(3), "Paragraph")
    };
    if r.changed() && !crate::pages::looks_like_markup(&t) {
        let max = if heading { crate::pages::MAX_TITLE } else { crate::pages::MAX_TEXT };
        set_kind(app, page, block, |k| match k {
            Kind::Heading { text } | Kind::Text { text } => *text = t.chars().take(max).collect(),
            _ => {}
        });
    }
}

/// In Edit: move a block up or down, or take it off.
fn edit_controls(ui: &mut egui::Ui, app: &mut App, page: u64, b: &Block, index: usize) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(crate::pages::block_words(&b.kind)).color(FOG()).size(ts(13.0)));
        let Some(pi) = app.page_index(page) else { return };
        let n = app.pages[pi].blocks.len();
        if index > 0 && quiet(ui, "Move up").clicked() {
            app.pages[pi].blocks.swap(index, index - 1);
        }
        if index + 1 < n && quiet(ui, "Move down").clicked() {
            app.pages[pi].blocks.swap(index, index + 1);
        }
        if n > 1 && quiet(ui, "Remove").clicked() {
            app.pages[pi].blocks.remove(index);
        }
    });
}

fn add_block_row(ui: &mut egui::Ui, app: &mut App, page: u64) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Add").color(FOG()).size(ts(14.0)));
        let Some(pi) = app.page_index(page) else { return };
        let id = app.pages[pi].next_block();
        let add = |kind: Kind| Block { id, kind, source: None, data: Default::default() };
        if quiet(ui, "a heading").clicked() {
            app.pages[pi].blocks.push(add(Kind::Heading { text: "New heading".into() }));
        }
        if quiet(ui, "a paragraph").clicked() {
            app.pages[pi].blocks.push(add(Kind::Text { text: "Write here.".into() }));
        }
        if quiet(ui, "a checklist").clicked() {
            app.pages[pi].blocks.push(add(Kind::Checklist { title: "To do".into(), items: vec![crate::pages::Check { text: "First thing".into(), done: false }] }));
        }
    });
}

/// The house's checkbox on its own, for Edit.
fn check_box(ui: &mut egui::Ui, on: &mut bool, name: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let bx = Rect::from_center_size(r.center(), Vec2::splat(18.0));
    let p = ui.painter();
    if *on {
        p.rect_filled(bx, 5.0, LAUREL());
        p.line_segment([bx.left_center() + Vec2::new(4.0, 0.0), Pos2::new(bx.center().x - 1.0, bx.bottom() - 5.0)], Stroke::new(2.0_f32, BG_PANEL()));
        p.line_segment([Pos2::new(bx.center().x - 1.0, bx.bottom() - 5.0), bx.right_top() + Vec2::new(-4.0, 4.0)], Stroke::new(2.0_f32, BG_PANEL()));
    } else {
        p.rect_stroke(bx, 5.0, Stroke::new(1.5_f32, FOG()));
    }
    if resp.has_focus() {
        p.rect_stroke(bx.expand(3.0), 7.0, Stroke::new(2.0_f32, AMBER()));
    }
    named(ui, &resp, egui::WidgetType::Checkbox, name, Some(*on));
    if resp.clicked() {
        *on = !*on;
        return true;
    }
    false
}

fn check_row(ui: &mut egui::Ui, on: &mut bool, text: &str, key: (u64, u64, usize)) -> bool {
    let w = ui.available_width();
    let g = ui.painter().layout(text.to_string(), text_font(15.0), CREAM(), w - 40.0);
    let h = g.size().y.max(ts(15.0) * 1.6) + 8.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let bx = Rect::from_center_size(Pos2::new(r.left() + 11.0, r.top() + h / 2.0), Vec2::splat(18.0));
    let p = ui.painter();
    if resp.hovered() || resp.has_focus() {
        p.rect_filled(r, 8.0, BG_CARD_HI().gamma_multiply(0.6));
    }
    if *on {
        p.rect_filled(bx, 5.0, LAUREL());
        p.line_segment([bx.left_center() + Vec2::new(4.0, 0.0), Pos2::new(bx.center().x - 1.0, bx.bottom() - 5.0)], Stroke::new(2.0_f32, BG_PANEL()));
        p.line_segment([Pos2::new(bx.center().x - 1.0, bx.bottom() - 5.0), bx.right_top() + Vec2::new(-4.0, 4.0)], Stroke::new(2.0_f32, BG_PANEL()));
    } else {
        p.rect_stroke(bx, 5.0, Stroke::new(1.5_f32, FOG()));
    }
    let col = if *on { FOG() } else { CREAM() };
    let gy = r.top() + (h - g.size().y) / 2.0;
    let g = ui.painter().layout(text.to_string(), text_font(15.0), col, w - 40.0);
    let gw = g.size().x;
    ui.painter().galley(Pos2::new(r.left() + 30.0, gy), g, col);
    if *on {
        // done items are struck through: not colour alone
        ui.painter().hline(r.left() + 30.0..=r.left() + 30.0 + gw, gy + ts(15.0) * 0.62, Stroke::new(1.0_f32, FOG()));
    }
    named(ui, &resp, egui::WidgetType::Checkbox, text, Some(*on));
    let _ = key;
    if resp.clicked() {
        *on = !*on;
        return true;
    }
    false
}

fn image(ui: &mut egui::Ui, key: (u64, u64), png: &str, w: u32, h: u32, alt: &str) {
    let id = egui::Id::new(("page_image", key, png.len()));
    let tex = ui.ctx().memory_mut(|m| m.data.get_temp::<egui::TextureHandle>(id));
    let tex = match tex {
        Some(t) => Some(t),
        None => {
            let bytes = crate::addonserve::unbase64(png);
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok().map(|img| {
                let rgba = img.to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
                let t = ui.ctx().load_texture(format!("page-image-{}-{}", key.0, key.1), ci, egui::TextureOptions::LINEAR);
                ui.ctx().memory_mut(|m| m.data.insert_temp(id, t.clone()));
                t
            })
        }
    };
    let Some(tex) = tex else {
        fog_line(ui, "This picture couldn't be shown.");
        return;
    };
    let max = ui.available_width().min(760.0);
    let scale = (max / w.max(1) as f32).min(1.0);
    let size = Vec2::new(w as f32 * scale, h as f32 * scale);
    let (r, resp) = ui.allocate_exact_size(size, Sense::hover());
    let mut shape = egui::epaint::RectShape::filled(r, egui::Rounding::same(8.0), Color32::WHITE);
    shape.fill_texture_id = tex.id();
    shape.uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    ui.painter().add(shape);
    name_only(ui, &resp, &format!("Picture: {alt}"));
}

fn button(ui: &mut egui::Ui, app: &mut App, p: &Page, block: u64, label: &str, a: &Action, tried: bool) {
    let confirm = VIEW.with(|v| v.borrow().confirm) == Some((p.id, block));
    let plan = crate::pages::button_plan(app, a);
    let busy = app.button_jobs.iter().any(|j| j.0 == p.id && j.1 == block);
    if action(ui, Icon::Play, label, CREAM(), plan.is_ok() && !busy && !confirm).clicked() {
        if crate::pages::must_confirm(app, p, a, tried) {
            VIEW.with(|v| v.borrow_mut().confirm = Some((p.id, block)));
        } else {
            let r = app.run_button(p.id, block);
            app.button_said.insert((p.id, block), r.unwrap_or_else(|e| format!("It didn't work: {e}")));
        }
    }
    if let Err(e) = &plan {
        ui.add(egui::Label::new(RichText::new(e).color(CORAL()).size(ts(13.5))).wrap());
    }
    if confirm {
        if let Ok(plan) = &plan {
            ui.add_space(8.0);
            // the asking card: exactly what pressing it does
            crate::widgets::needs_frame().show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(640.0));
                needs_title(ui, "This button will:");
                ui.add(egui::Label::new(RichText::new(plan).color(ASK_INK).size(ts(14.5))).wrap());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if crate::widgets::ember_action(ui, Icon::Check, "Do it").clicked() {
                        let r = app.run_button(p.id, block);
                        app.button_said.insert((p.id, block), r.unwrap_or_else(|e| format!("It didn't work: {e}")));
                        VIEW.with(|v| v.borrow_mut().confirm = None);
                    }
                    if crate::widgets::ember_action(ui, Icon::Cross, "Cancel").clicked() {
                        VIEW.with(|v| v.borrow_mut().confirm = None);
                    }
                });
            });
        }
    }
    if busy {
        fog_line(ui, "Working on it\u{2026}");
    } else if let Some(said) = app.button_said.get(&(p.id, block)) {
        fog_line(ui, said);
    }
}

const ASK_INK: Color32 = Color32::from_rgb(0x2A, 0x0F, 0x00);

// ------------------------------------------------------------------ comments

/// A small "Comment" mark on a block while the pointer or focus is on it.
fn comment_mark(ui: &mut egui::Ui, app: &mut App, p: &Page, b: &Block, r: Rect) {
    if printing() || p.agent_id.is_none() || matches!(b.kind, Kind::Button { .. }) {
        return;
    }
    let _ = app;
    if hover_marks(ui, r, ("page_comment", p.id, b.id), &[(Icon::Quote, "Comment: ask for a change here")]) == Some(0) {
        VIEW.with(|v| v.borrow_mut().comment = Some((p.id, b.id, String::new())));
    }
}

fn comment_field(ui: &mut egui::Ui, app: &mut App, p: &Page, blocks: &[Block]) {
    if printing() {
        return;
    }
    let Some((page, block, mut words)) = VIEW.with(|v| v.borrow().comment.clone()) else { return };
    if page != p.id || !blocks.iter().any(|b| b.id == block) {
        return;
    }
    let who = p.agent_id.and_then(|a| app.agent_by_id(a)).map(|a| a.name.clone()).unwrap_or_default();
    let what = p.block(block).map(|b| crate::pages::block_words(&b.kind)).unwrap_or_default();
    ui.add_space(6.0);
    fog_line(ui, &format!("What should change in {what}? Only this part changes."));
    let r = add_named_text(ui, egui::TextEdit::multiline(&mut words).desired_rows(2).desired_width(ui.available_width().min(560.0)).font(text_font(14.0)), "Your comment");
    if !r.has_focus() && words.is_empty() {
        r.request_focus();
    }
    let mut close = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if action(ui, Icon::Send, &format!("Ask {who}"), CREAM(), !words.trim().is_empty()).clicked() {
            match app.comment_on_block(page, block, &words) {
                Ok(s) => app.say(s),
                Err(e) => app.say(e),
            }
            close = true;
        }
        if quiet(ui, "Cancel").clicked() {
            close = true;
        }
    });
    VIEW.with(|v| v.borrow_mut().comment = if close { None } else { Some((page, block, words)) });
}

fn pending_request(ui: &mut egui::Ui, app: &App, p: &Page, b: &Block) {
    if printing() {
        return;
    }
    if let Some(r) = p.requests.iter().find(|r| r.block == b.id) {
        let who = app.agent_by_id(r.agent_id).map(|a| a.name.clone()).unwrap_or_default();
        fog_line(ui, &format!("You asked {who} to change this, {}.", crate::pages::ago(r.when, crate::routines::now())));
    }
}

// ------------------------------------------------------------------ tables

/// A table that stays quick at 2,000 rows: only the rows in sight are
/// drawn. Number columns line up on the right; an empty cell is a dash.
/// On paper, a table shows this many rows.
pub const PRINT_ROWS: usize = 300;

pub fn table(ui: &mut egui::Ui, key: (u64, u64), columns: &[String], rows: &[Vec<Option<String>>]) {
    if columns.is_empty() {
        fog_line(ui, "No columns yet.");
        return;
    }
    let size = ts(14.0);
    let font = text_font(14.0);
    let head = egui::FontId::new(size, strong_family());
    let row_h = size * 1.9;
    // widths from the header and the first rows
    let numeric: Vec<bool> = (0..columns.len()).map(|c| {
        let mut any = false;
        let all = rows.iter().take(200).all(|r| match r.get(c).cloned().flatten() {
            None => true,
            Some(t) => {
                any = true;
                crate::pages::parse_number(&t).is_some()
            }
        });
        all && any
    }).collect();
    let mut widths: Vec<f32> = columns.iter().enumerate().map(|(c, name)| {
        let mut w = crate::widgets::strong_width(ui, name, 14.0);
        for r in rows.iter().take(60) {
            if let Some(t) = r.get(c).cloned().flatten() {
                w = w.max(crate::widgets::text_width(ui, &t, 14.0));
            }
        }
        w.clamp(60.0, 320.0) + 24.0
    }).collect();
    let avail = ui.available_width();
    let total: f32 = widths.iter().sum();
    if total < avail {
        let extra = (avail - total) / widths.len() as f32;
        for w in &mut widths {
            *w += extra.min(80.0);
        }
    }
    let total: f32 = widths.iter().sum::<f32>().max(avail.min(total.max(1.0)));
    if printing() {
        // paper has no scrolling: the columns fit the width, the rows run on
        let fit = (avail / total).min(1.0);
        let widths: Vec<f32> = widths.iter().map(|w| w * fit).collect();
        let total = total * fit;
        let (hr, _) = ui.allocate_exact_size(Vec2::new(total, row_h), Sense::hover());
        let mut x = hr.left();
        for (c, name) in columns.iter().enumerate() {
            cell_text(ui, Rect::from_min_size(Pos2::new(x, hr.top()), Vec2::new(widths[c], row_h)), name, &head, FOG(), numeric[c]);
            x += widths[c];
        }
        ui.painter().hline(hr.x_range(), hr.bottom(), Stroke::new(1.0_f32, BG_LINE()));
        ui.spacing_mut().item_spacing.y = 0.0;
        for row in rows.iter().take(PRINT_ROWS) {
            let (r, _) = ui.allocate_exact_size(Vec2::new(total, row_h), Sense::hover());
            let mut x = r.left();
            for c in 0..columns.len() {
                let cell = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(widths[c], row_h));
                match row.get(c).cloned().flatten() {
                    Some(t) => cell_text(ui, cell, &t, &font, CREAM(), numeric[c]),
                    None => cell_text(ui, cell, "\u{2014}", &font, FOG(), numeric[c]),
                }
                x += widths[c];
            }
            ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, BG_LINE().gamma_multiply(0.6)));
        }
        ui.spacing_mut().item_spacing.y = 6.0;
        if rows.len() > PRINT_ROWS {
            fog_line(ui, &format!("The first {PRINT_ROWS} rows of {}; export the table itself for all of them.", rows.len()));
        }
        return;
    }
    egui::ScrollArea::horizontal().id_salt(("page_table_x", key)).auto_shrink([false, true]).show(ui, |ui| {
        let (hr, _) = ui.allocate_exact_size(Vec2::new(total, row_h), Sense::hover());
        let mut x = hr.left();
        for (c, name) in columns.iter().enumerate() {
            let cell = Rect::from_min_size(Pos2::new(x, hr.top()), Vec2::new(widths[c], row_h));
            cell_text(ui, cell, name, &head, FOG(), numeric[c]);
            x += widths[c];
        }
        ui.painter().hline(hr.x_range(), hr.bottom(), Stroke::new(1.0_f32, BG_LINE()));
        egui::ScrollArea::vertical().id_salt(("page_table_y", key)).max_height(row_h * 14.0).min_scrolled_height(row_h * rows.len().min(14) as f32).auto_shrink([false, true]).show_rows(ui, row_h, rows.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for i in range {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(total, row_h), Sense::hover());
                if resp.hovered() {
                    ui.painter().rect_filled(r, 6.0, BG_CARD_HI().gamma_multiply(0.5));
                }
                let mut x = r.left();
                for (c, _) in columns.iter().enumerate() {
                    let cell = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(widths[c], row_h));
                    match rows[i].get(c).cloned().flatten() {
                        Some(t) => cell_text(ui, cell, &t, &font, CREAM(), numeric[c]),
                        None => cell_text(ui, cell, "\u{2014}", &font, FOG(), numeric[c]),
                    }
                    x += widths[c];
                }
                ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, BG_LINE().gamma_multiply(0.6)));
            }
        });
    });
}

fn cell_text(ui: &egui::Ui, cell: Rect, text: &str, font: &egui::FontId, col: Color32, right: bool) {
    let inner = cell.shrink2(Vec2::new(12.0, 0.0));
    let mut job = egui::text::LayoutJob::simple_singleline(text.replace('\n', " "), font.clone(), col);
    job.wrap = egui::text::TextWrapping::truncate_at_width(inner.width().max(10.0));
    let g = ui.painter().layout_job(job);
    let x = if right { inner.right() - g.size().x } else { inner.left() };
    ui.painter().with_clip_rect(cell).galley(Pos2::new(x, cell.center().y - g.size().y / 2.0), g, col);
}

// ------------------------------------------------------------------ charts

/// The chart in one sentence, for VoiceOver.
pub fn chart_words(title: &str, chart: Chart, unit: &str, labels: &[String], series: &[Series]) -> String {
    let kind = match chart {
        Chart::Line => "Line chart",
        Chart::Bar => "Bar chart",
        Chart::Share => "Share of a whole",
    };
    let mut out = format!("{kind}: {title}.");
    if chart == Chart::Share {
        let s = series.first();
        let total: f64 = s.map(|s| s.values.iter().flatten().sum()).unwrap_or(0.0);
        for (i, l) in labels.iter().enumerate() {
            match s.and_then(|s| s.values.get(i).copied().flatten()) {
                Some(v) if total > 0.0 => out.push_str(&format!(" {l} {}, {:.0}%.", crate::pages::fmt_number(v, unit), v / total * 100.0)),
                _ => out.push_str(&format!(" {l}: no value.")),
            }
        }
        return out;
    }
    for (k, s) in series.iter().enumerate() {
        let pts: Vec<(usize, f64)> = s.values.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v))).collect();
        let gaps = s.values.len() - pts.len();
        let shape = SHAPES[k % 5];
        match (pts.first(), pts.last(), pts.iter().cloned().fold(None::<(usize, f64)>, |m, p| if m.is_none_or(|m| p.1 > m.1) { Some(p) } else { m })) {
            (Some(a), Some(b), Some(hi)) => {
                let lab = |i: usize| labels.get(i).cloned().unwrap_or_default();
                out.push_str(&format!(
                    " {} ({shape}): from {} at {} to {} at {}, highest {} at {}.",
                    s.name,
                    crate::pages::fmt_number(a.1, unit),
                    lab(a.0),
                    crate::pages::fmt_number(b.1, unit),
                    lab(b.0),
                    crate::pages::fmt_number(hi.1, unit),
                    lab(hi.0)
                ));
            }
            _ => out.push_str(&format!(" {}: no values.", s.name)),
        }
        if gaps > 0 {
            out.push_str(&format!(" {gaps} missing."));
        }
    }
    out
}

/// "Nice" steps for an axis: 1, 2 or 5 times a power of ten.
/// Counts get whole-number steps; a flat line at zero gets 0 to 1, never
/// a made-up negative.
pub fn nice_ticks_for(lo: f64, hi: f64, n: usize, whole: bool) -> Vec<f64> {
    let (lo, hi) = if (hi - lo).abs() < 1e-9 {
        if lo >= 0.0 { (lo.min(0.0), lo.max(0.0) + if whole { 4.0 } else { 1.0 }) } else { (lo - 1.0, hi + 1.0) }
    } else {
        (lo, hi)
    };
    let raw = (hi - lo) / n.max(1) as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let mut step = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    if whole {
        step = step.max(1.0).round();
    }
    let start = (lo / step).floor() * step;
    let mut v = Vec::new();
    let mut t = start;
    while t <= hi + step * 0.5 && v.len() < 12 {
        v.push(t);
        t += step;
    }
    v
}

fn draw_chart(ui: &mut egui::Ui, key: (u64, u64), title: &str, chart: Chart, unit: &str, labels: &[String], series: &[Series]) {
    let words = chart_words(title, chart, unit, labels, series);
    if labels.is_empty() || series.is_empty() {
        fog_line(ui, "No values to draw yet.");
        return;
    }
    if chart == Chart::Share {
        share(ui, key, unit, labels, series, &words);
        return;
    }
    let w = ui.available_width();
    let h = (w * 0.38).clamp(ts(15.0) * 11.0, 320.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    name_only(ui, &resp, &words);
    let p = ui.painter_at(r);
    let all: Vec<f64> = series.iter().flat_map(|s| s.values.iter().flatten().copied()).collect();
    if all.is_empty() {
        p.text(r.center(), Align2::CENTER_CENTER, "No values yet", text_font(14.0), FOG());
        return;
    }
    let lo = all.iter().cloned().fold(f64::INFINITY, f64::min).min(0.0);
    let hi = all.iter().cloned().fold(f64::NEG_INFINITY, f64::max).max(0.0);
    let whole = all.iter().all(|v| v.fract() == 0.0);
    let ticks = nice_ticks_for(lo, hi, 4, whole);
    let (t0, t1) = (*ticks.first().unwrap_or(&lo), *ticks.last().unwrap_or(&hi));
    let font = text_font(13.0);
    // measured in the very font they're drawn in, so nothing runs past
    let wide = |t: &str| ui.painter().layout_no_wrap(t.to_string(), font.clone(), FOG()).size().x;
    let label_w = ticks.iter().map(|t| wide(&crate::pages::fmt_number(*t, unit))).fold(0.0, f32::max) + 12.0;
    let names_w = if chart == Chart::Line { series.iter().map(|s| wide(&s.name)).fold(0.0, f32::max).min(w * 0.3) + 26.0 } else { 0.0 };
    // room above the plot for the tallest bar's figure
    let head = if chart == Chart::Bar { ts(13.0) * 1.6 } else { 8.0 };
    let plot = Rect::from_min_max(Pos2::new(r.left() + label_w, r.top() + head), Pos2::new(r.right() - names_w, r.bottom() - ts(13.0) * 1.9));
    let y_of = |v: f64| plot.bottom() - ((v - t0) / (t1 - t0).max(1e-9)) as f32 * plot.height();
    for t in &ticks {
        let y = y_of(*t);
        p.hline(plot.x_range(), y, Stroke::new(1.0_f32, if t.abs() < 1e-9 { FOG().gamma_multiply(0.6) } else { BG_LINE() }));
        p.text(Pos2::new(r.left() + label_w - 8.0, y), Align2::RIGHT_CENTER, crate::pages::fmt_number(*t, unit), font.clone(), FOG());
    }
    let n = labels.len();
    let slot = plot.width() / n.max(1) as f32;
    let x_of = |i: usize| plot.left() + slot * (i as f32 + 0.5);
    // x labels, thinned so they never overlap
    let widest = labels.iter().map(|l| wide(l)).fold(0.0, f32::max) + 10.0;
    let every = ((widest / slot).ceil() as usize).max(1);
    for (i, l) in labels.iter().enumerate() {
        if i % every == 0 {
            p.text(Pos2::new(x_of(i), plot.bottom() + 6.0), Align2::CENTER_TOP, l, font.clone(), FOG());
        }
    }
    let hover = resp.hover_pos().filter(|h| plot.contains(*h)).map(|h| (((h.x - plot.left()) / slot) as usize).min(n - 1));
    match chart {
        Chart::Line => {
            for (k, s) in series.iter().enumerate() {
                let col = series_colour(k);
                // a gap breaks the line: no value is never drawn as zero
                let mut run: Vec<Pos2> = Vec::new();
                let flush = |run: &mut Vec<Pos2>| {
                    if run.len() > 1 {
                        p.add(egui::Shape::line(run.clone(), Stroke::new(2.2_f32, col)));
                    }
                    run.clear();
                };
                for (i, v) in s.values.iter().enumerate() {
                    match v {
                        Some(v) => run.push(Pos2::new(x_of(i), y_of(*v))),
                        None => {
                            flush(&mut run);
                            // a gap shows as a small open notch on the axis
                            p.circle_stroke(Pos2::new(x_of(i), plot.bottom()), 3.0, Stroke::new(1.0_f32, FOG()));
                        }
                    }
                }
                flush(&mut run);
                for (i, v) in s.values.iter().enumerate() {
                    if let Some(v) = v {
                        if n <= 40 || hover == Some(i) {
                            mark(&p, Pos2::new(x_of(i), y_of(*v)), k, 3.6, col);
                        }
                    }
                }
                // the series named at its last value: no legend to look up
                if let Some((i, v)) = s.values.iter().enumerate().rev().find_map(|(i, v)| v.map(|v| (i, v))) {
                    let at = Pos2::new(x_of(i) + 8.0, y_of(v));
                    mark(&p, Pos2::new(plot.right() + 10.0, at.y), k, 3.6, col);
                    p.text(Pos2::new(plot.right() + 18.0, at.y), Align2::LEFT_CENTER, &s.name, font.clone(), CREAM());
                }
            }
        }
        Chart::Bar => {
            let m = series.len() as f32;
            let bw = (slot * 0.72 / m).min(46.0);
            let zero = y_of(0.0_f64.clamp(t0, t1));
            for (k, s) in series.iter().enumerate() {
                let col = series_colour(k);
                for (i, v) in s.values.iter().enumerate() {
                    let cx = x_of(i) - bw * m / 2.0 + bw * (k as f32 + 0.5);
                    match v {
                        Some(v) => {
                            let y = y_of(*v);
                            let br = Rect::from_min_max(Pos2::new(cx - bw / 2.0 + 1.0, y.min(zero)), Pos2::new(cx + bw / 2.0 - 1.0, y.max(zero)));
                            p.rect_filled(br, egui::Rounding { nw: 3.0, ne: 3.0, sw: 0.0, se: 0.0 }, col);
                            hatch(&p, br, k);
                            if bw >= ts(13.0) * 1.6 && n * series.len() <= 24 {
                                p.text(Pos2::new(cx, br.top() - 3.0), Align2::CENTER_BOTTOM, crate::pages::fmt_number(*v, unit), font.clone(), CREAM());
                            }
                        }
                        None => {
                            p.text(Pos2::new(cx, zero - 3.0), Align2::CENTER_BOTTOM, "\u{2013}", font.clone(), FOG());
                        }
                    }
                }
            }
        }
        Chart::Share => {}
    }
    if let Some(i) = hover {
        p.vline(x_of(i), plot.y_range(), Stroke::new(1.0_f32, FOG().gamma_multiply(0.5)));
        let lines: Vec<String> = series.iter().map(|s| format!("{}: {}", s.name, s.values.get(i).copied().flatten().map(|v| crate::pages::fmt_number(v, unit)).unwrap_or_else(|| "no value".into()))).collect();
        resp.on_hover_text(format!("{}\n{}", labels.get(i).cloned().unwrap_or_default(), lines.join("\n")));
    }
    if chart == Chart::Bar && series.len() > 1 {
        legend(ui, series);
    }
}

fn legend(ui: &mut egui::Ui, series: &[Series]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        for (k, s) in series.iter().enumerate() {
            let (r, _) = ui.allocate_exact_size(Vec2::new(16.0, 14.0), Sense::hover());
            ui.painter().rect_filled(r, 3.0, series_colour(k));
            hatch(ui.painter(), r, k);
            ui.label(RichText::new(&s.name).color(CREAM()).size(ts(13.0)));
        }
    });
}

/// Parts of a whole: one bar cut into its parts, each named under it with
/// its figure and share.
fn share(ui: &mut egui::Ui, key: (u64, u64), unit: &str, labels: &[String], series: &[Series], words: &str) {
    let s = &series[0];
    let total: f64 = s.values.iter().flatten().filter(|v| **v > 0.0).sum();
    let w = ui.available_width();
    let h = ts(15.0) * 2.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    name_only(ui, &resp, words);
    if total <= 0.0 {
        ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0_f32, BG_LINE()));
        fog_line(ui, "No values yet.");
        return;
    }
    let mut x = r.left();
    for (i, v) in s.values.iter().enumerate() {
        let Some(v) = v.filter(|v| *v > 0.0) else { continue };
        let pw = (v / total) as f32 * w;
        let part = Rect::from_min_max(Pos2::new(x, r.top()), Pos2::new(x + pw, r.bottom())).shrink2(Vec2::new(1.0, 0.0));
        ui.painter().rect_filled(part, 4.0, series_colour(i));
        hatch(ui.painter(), part, i);
        x += pw;
    }
    let _ = key;
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(20.0, 6.0);
        for (i, l) in labels.iter().enumerate() {
            let (sw, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
            ui.painter().rect_filled(sw, 3.0, series_colour(i));
            hatch(ui.painter(), sw, i);
            let text = match s.values.get(i).copied().flatten() {
                Some(v) => format!("{l}  {} \u{00b7} {:.0}%", crate::pages::fmt_number(v, unit), v / total * 100.0),
                None => format!("{l}  no value"),
            };
            ui.label(RichText::new(text).color(CREAM()).size(ts(14.0)));
        }
    });
}

// ------------------------------------------------------------------ pinned lists

/// Pages pinned to an agent's page, a room or Home: one quiet line each,
/// with the first figure. Returns nothing to draw when none are pinned.
pub fn pinned(ui: &mut egui::Ui, app: &mut App, pin: Pin) {
    let list: Vec<(u64, String, Option<String>)> = app
        .pages
        .iter()
        .filter(|p| p.pins.contains(&pin) && match pin {
            Pin::Agent(a) => p.agent_id == Some(a),
            _ => true,
        })
        .map(|p| {
            let fig = p.blocks.iter().find_map(|b| match &b.kind {
                Kind::Number { label, unit, value } => Some(format!("{} {}", value.map(|v| crate::pages::fmt_number(v, unit)).unwrap_or_else(|| "\u{2014}".into()), label.to_lowercase())),
                _ => None,
            });
            (p.id, p.title.clone(), fig)
        })
        .collect();
    if list.is_empty() {
        return;
    }
    for (id, title, fig) in list {
        ui.horizontal_wrapped(|ui| {
            if link(ui, &title).clicked() {
                open(app, id);
            }
            if let Some(f) = fig {
                ui.label(RichText::new(f).color(FOG()).size(ts(13.0)));
            }
        });
    }
}

/// Pictures: put a page in the state a view names.
pub fn demo_view(app: &mut App, page: u64, view: &str) {
    // the part a picture is about goes first, so it's in sight
    if let Some(pi) = app.page_index(page) {
        let want: fn(&Kind) -> bool = match view {
            "page-button" => |k| matches!(k, Kind::Button { .. }),
            "page-comment" => |k| matches!(k, Kind::Table { .. }),
            "page-edit" => |k| matches!(k, Kind::Checklist { .. }),
            _ => |_| false,
        };
        if let Some(k) = app.pages[pi].blocks.iter().position(|b| want(&b.kind)) {
            let b = app.pages[pi].blocks.remove(k);
            app.pages[pi].blocks.insert(0, b);
        }
    }
    let Some(p) = app.pages.iter().find(|p| p.id == page).cloned() else { return };
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        match view {
            "page-edit" => v.edit = true,
            "page-button" => {
                if let Some(b) = p.blocks.iter().find(|b| matches!(b.kind, Kind::Button { .. })) {
                    v.confirm = Some((page, b.id));
                }
            }
            "page-comment" => {
                if let Some(b) = p.blocks.iter().find(|b| matches!(b.kind, Kind::Table { .. })) {
                    v.comment = Some((page, b.id, "Add a column for how many days each task has been open".into()));
                }
            }
            _ => {}
        }
    });
}
