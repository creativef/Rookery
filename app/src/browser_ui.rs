// Rookery — the Browser page: every agent's own browser at a glance.
//
// Each agent with the browser on has a real Chrome window of its own (see
// engines/browser.rs). This page shows, per agent, whether that window is
// in use and by which run, the page it was last on, its last screenshot,
// and the buttons to bring it forward, stop the run, or clear its sign-ins.

use egui::{Rect, RichText, Stroke, Vec2};

use crate::engines::browser;
use crate::icons::{draw_avatar, Icon};
use crate::model::App;
use crate::theme::*;
use crate::widgets::*;

pub fn screen(ui: &mut egui::Ui, app: &mut App) {
    egui::ScrollArea::vertical().drag_to_scroll(false).id_salt("browsers").auto_shrink([false, false]).show(ui, |ui| {
        crate::widgets::follow_focus(ui);
        crate::library::addons_switch(ui, app);
        page(ui, app)
    });
    confirm_clear(ui.ctx(), app);
}

/// One agent's browser, as the page shows it.
struct Row {
    idx: usize,
    id: u64,
    name: String,
    seed: u64,
    palette: usize,
    status: String,
    busy: bool,
    url: String,
    title: String,
    shot: Option<std::path::PathBuf>,
    window: bool,
    note: Option<String>,
}

fn rows(app: &App) -> Vec<Row> {
    app.agents
        .iter()
        .enumerate()
        .filter(|(_, a)| a.web && a.provider.is_real() && !a.archived)
        .map(|(idx, a)| {
            let holder = browser::holder(a.id);
            let job = app.running_job(a.id).and_then(|q| a.queue.iter().find(|x| x.id == q)).map(|q| crate::model::shorten(&q.text, 60));
            let (status, busy) = if app.browser_runs.contains(&a.id) {
                (format!("In use by its run: \u{201c}{}\u{201d}", job.unwrap_or_default()), true)
            } else if let Some(pid) = holder {
                (format!("Window open, no run using it (Chrome process {pid})"), true)
            } else if app.runs.contains_key(&a.id) {
                ("Idle: its current run goes without the browser".to_string(), false)
            } else {
                ("Idle".to_string(), false)
            };
            Row {
                idx,
                id: a.id,
                name: a.name.clone(),
                seed: a.seed,
                palette: a.palette,
                status,
                busy,
                url: a.browser_url.clone(),
                title: a.browser_title.clone(),
                shot: browser::last_screenshot(a.id),
                window: holder.is_some(),
                note: app.browser_for(a.id).err(),
            }
        })
        .collect()
}

fn page(ui: &mut egui::Ui, app: &mut App) {
    page_header(ui, "Browser", "Each agent with the browser on has a Chrome window of its own, with its own sign-ins. Watch it, bring it forward, or clear what it's signed in to.");
    ui.add_space(10.0);
    let rows = rows(app);
    if rows.is_empty() {
        empty_state(ui, "No agent has a browser yet. With one, an agent can open pages, read them, click and fill in forms, in a window you can watch. It asks you to sign in when a site needs it, and never sees saved passwords.");
        let candidates: Vec<(u64, String)> = app.agents.iter().filter(|a| a.provider.is_real() && !a.archived).map(|a| (a.id, a.name.clone())).collect();
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for (id, name) in candidates {
                if action(ui, Icon::Viewfinder, &format!("Turn it on for {name}"), IRIS(), true).clicked() {
                    if let Some(a) = app.agents.iter_mut().find(|a| a.id == id) {
                        a.web = true;
                    }
                    app.say(format!("{name} has a browser from its next message"));
                }
            }
        });
        return;
    }
    for r in rows {
        row(ui, app, r);
        ui.add_space(8.0);
    }
    // the rest of the page: who else could have one
    let others: Vec<(u64, String)> = app.agents.iter().filter(|a| a.provider.is_real() && !a.archived && !a.web).map(|a| (a.id, a.name.clone())).collect();
    if !others.is_empty() {
        ui.add_space(10.0);
        section_label(ui, "give another agent a browser");
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for (id, name) in others {
                if crate::widgets::link(ui, &format!("Turn it on for {name}")).clicked() {
                    if let Some(a) = app.agents.iter_mut().find(|a| a.id == id) {
                        a.web = true;
                    }
                    app.say(format!("{name} has a browser from its next message"));
                }
            }
        });
        ui.label(RichText::new("It opens pages, reads them, clicks and fills in forms, in a window you can watch. It asks you to sign in when a site needs it and never sees saved passwords.").color(FOG()).size(crate::theme::ts(11.5)));
    }
}

/// Before the first screenshot: a small drawn browser window with the page
/// it's on (or will open), so the row still shows something useful.
fn last_page_card(ui: &mut egui::Ui, size: Vec2, r: &Row) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect(rect, egui::Rounding::same(R_INNER), BG_CARD(), Stroke::new(1.0_f32, BG_LINE()));
    // the window's top bar, with three quiet dots and the address
    let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 22.0));
    p.rect_filled(bar, egui::Rounding { nw: R_INNER, ne: R_INNER, sw: 0.0, se: 0.0 }, BG_CARD_HI());
    for k in 0..3 {
        p.circle_filled(egui::pos2(bar.left() + 10.0 + k as f32 * 8.0, bar.center().y), 2.5, BG_LINE());
    }
    let host = r.url.split("//").nth(1).unwrap_or(&r.url).split('/').next().unwrap_or("").to_string();
    let font = crate::theme::text_font(10.0);
    // the address stays inside the bar, cut with "…" if it must be
    let mut host = if host.is_empty() { "about:blank".to_string() } else { host };
    let room = bar.width() - 38.0 - 8.0;
    while host.chars().count() > 4 && p.layout_no_wrap(host.clone(), font.clone(), FOG()).size().x > room {
        host = format!("{}\u{2026}", host.chars().take(host.chars().count().saturating_sub(3)).collect::<String>());
    }
    p.text(egui::pos2(bar.left() + 38.0, bar.center().y), egui::Align2::LEFT_CENTER, host, font, FOG());
    // the agent's face and the page title
    let face = Rect::from_center_size(egui::pos2(rect.center().x, bar.bottom() + 34.0), Vec2::splat(36.0));
    draw_avatar(p, face, r.seed, r.palette);
    let line = if r.url.is_empty() {
        format!("Opens when {} needs the web", r.name)
    } else if r.title.is_empty() {
        "Its last page".to_string()
    } else {
        r.title.clone()
    };
    let font = crate::theme::text_font(10.5);
    let mut shown = line.clone();
    while shown.chars().count() > 4 && p.layout_no_wrap(shown.clone(), font.clone(), FOG()).size().x > rect.width() - 16.0 {
        shown = format!("{}\u{2026}", shown.chars().take(shown.chars().count().saturating_sub(3)).collect::<String>().trim_end());
    }
    p.text(egui::pos2(rect.center().x, rect.bottom() - 18.0), egui::Align2::CENTER_CENTER, shown, font, FOG());
}

fn row(ui: &mut egui::Ui, app: &mut App, r: Row) {
    card_frame(BG_PANEL()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            // the last screenshot, or a quiet placeholder
            let watching = app.browser_watch.contains(&r.id);
            let size = if watching { Vec2::new(480.0, 300.0) } else { Vec2::new(200.0, 125.0) };
            if watching {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            }
            match thumb(ui.ctx(), app, r.id, r.shot.as_deref()) {
                Some(tex) => {
                    ui.add(egui::Image::new(&tex).fit_to_exact_size(size).rounding(R_INNER));
                }
                None => last_page_card(ui, size, &r),
            }
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
                    draw_avatar(ui.painter(), rect, r.seed, r.palette);
                    ui.label(RichText::new(&r.name).color(CREAM()).size(crate::theme::ts(14.0)).strong());
                    chip(ui, None, if r.busy { "in use" } else { "idle" }, if r.busy { LAUREL() } else { FOG() });
                });
                // the status line only when it says more than the chip
                if r.status != "Idle" {
                    ui.label(RichText::new(&r.status).color(FOG()).size(crate::theme::ts(11.5)));
                }
                ui.add_space(2.0);
                if r.url.is_empty() {
                    ui.label(RichText::new("It hasn't opened a page yet.").color(DIM()).size(crate::theme::ts(11.5)));
                } else {
                    let title = if r.title.is_empty() { r.url.clone() } else { r.title.clone() };
                    ui.label(RichText::new(crate::model::shorten(&title, 80)).color(CREAM()).size(crate::theme::ts(12.5)));
                    ui.label(RichText::new(crate::model::shorten(&r.url, 90)).color(DIM()).size(crate::theme::ts(11.5)))
                        .on_hover_text(&r.url);
                }
                if let Some(n) = &r.note {
                    ui.label(RichText::new(n).color(CORAL()).size(crate::theme::ts(11.0)));
                }
                ui.add_space(6.0);
                let holding = app.browser_control.contains(&r.id);
                if holding {
                    crate::widgets::needs_frame().inner_margin(egui::Margin::symmetric(10.0, 6.0)).show(ui, |ui| {
                        ui.label(RichText::new(format!("You have the browser. {}'s next browser step waits until you hand it back.", r.name)).color(CREAM()).size(crate::theme::ts(12.0)));
                    });
                    ui.add_space(4.0);
                }
                ui.horizontal_wrapped(|ui| {
                    let live_tip = "A picture of its browser every couple of seconds, here. The agent doesn't see these pictures.";
                    if action(ui, Icon::Viewfinder, if watching { "Stop watching" } else { "Watch live" }, IRIS(), true).on_hover_text(live_tip).clicked() {
                        app.watch_browser(r.id, !watching);
                    }
                    if holding {
                        if ember_action(ui, Icon::Play, "Hand back").clicked() {
                            app.hand_back_browser(r.id);
                        }
                    } else if action(ui, Icon::Pause, "Take control", CREAM(), r.window).on_hover_text("Pause its browser and bring the window forward, so you can click and type yourself").on_disabled_hover_text("Its window opens when the agent uses the browser.").clicked() {
                        app.take_browser(r.id);
                    }
                    if action(ui, Icon::Viewfinder, "Show window", IRIS(), r.window).on_disabled_hover_text("Its window opens when the agent uses the browser.").clicked() {
                        app.show_browser_window(r.id);
                    }
                    let running = app.runs.contains_key(&r.id);
                    if running && action(ui, Icon::Stop, "Stop", CORAL(), true).on_hover_text("Stop its run").clicked() {
                        let keep = app.selected;
                        app.selected = r.idx;
                        app.stop_agent();
                        app.selected = keep;
                    }
                    if action(ui, Icon::Quill, "Teach a task", AMBER(), !running && !r.busy && app.teaching.is_none()).on_hover_text("Show it once in this browser; it drafts a skill from what you did").on_disabled_hover_text("Its browser is busy, or a teaching is already going").clicked() {
                        crate::showme_ui::open_setup(r.id);
                    }
                    if quiet(ui, "Clear sign-ins").clicked() {
                        app.browser_clear = Some(r.id);
                    }
                    // last in the row, so it wraps instead of sliding under the links
                    let n = app.agents[r.idx].browser_logins.len();
                    ui.label(RichText::new(format!("{n} saved login{}", if n == 1 { "" } else { "s" })).color(DIM()).size(crate::theme::ts(11.0)));
                });
            });
        });
    });
}

/// The screenshot as a texture, loaded again only when it changes.
fn thumb(ctx: &egui::Context, app: &mut App, id: u64, shot: Option<&std::path::Path>) -> Option<egui::TextureHandle> {
    let shot = shot?;
    // the live picture keeps its name and changes underneath
    let when = std::fs::metadata(shot).and_then(|m| m.modified()).ok();
    if let Some((p, w, t)) = app.browser_thumbs.get(&id) {
        if p == shot && *w == when {
            return Some(t.clone());
        }
    }
    let img = image::open(shot).ok()?.thumbnail(960, 600).to_rgba8();
    let (w, h) = img.dimensions();
    let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    let tex = ctx.load_texture(format!("browser-shot-{id}"), color, egui::TextureOptions::LINEAR);
    app.browser_thumbs.insert(id, (shot.to_path_buf(), when, tex.clone()));
    Some(tex)
}

fn confirm_clear(ctx: &egui::Context, app: &mut App) {
    let Some(id) = app.browser_clear else { return };
    let name = app.agent_by_id(id).map(|a| a.name.clone()).unwrap_or_default();
    let mut close = false;
    crate::widgets::name_id(ctx, egui::Id::new("Clear sign-ins?"), "Clear sign-ins?");
    egui::Window::new("Clear sign-ins?")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(crate::theme::float_frame())
        .show(ctx, |ui| {
            ui.set_max_width(400.0);
            ui.label(RichText::new(format!("Clear sign-ins for {name}?")).color(CREAM()).size(crate::theme::ts(26.0)).family(crate::theme::strong_family()));
            ui.add(
                egui::Label::new(
                    RichText::new("This deletes its browser profile: every site it's signed in to, its cookies and saved site data. Saved logins in the Keychain stay. This can't be undone.")
                        .color(FOG())
                        .size(crate::theme::ts(12.0)),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if action(ui, Icon::Cross, "Clear sign-ins", CORAL(), true).clicked() {
                    app.clear_browser(id);
                    close = true;
                }
                if quiet(ui, "Cancel").clicked() {
                    close = true;
                }
            });
        });
    if close {
        app.browser_clear = None;
    }
}
