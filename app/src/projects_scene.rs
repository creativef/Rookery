//! The houses of the Projects page: three on the street, or one beside a
//! project's page with a name and a line under each room. In 3D through
//! alive/site.rs, drawn flat where 3D isn't working.

use egui::{Color32, Rect, Sense, Stroke, Ui, Vec2};

use crate::alive::bird::Pose;
use crate::alive::site::{self, Site, ROOMS};
use crate::alive::{Out, Who};
use crate::canvas::hx;
use crate::model::App;
use crate::projects::*;
use crate::projects_ui::*;
use crate::theme::*;
use crate::widgets::named;

/// How far apart the houses stand on the street, in the scene's own size:
/// as wide as the cards under them, when the view allows.
fn spread(n: usize, size: Vec2) -> f32 {
    let high = site::TOP + 4.4;
    let wide = high * size.x / size.y.max(1.0) / n.max(1) as f32;
    (wide.clamp(12.6, 24.0) * 4.0).round() / 4.0
}

/// Which rooms the team gets: each its own kind, unless a neighbour has it.
fn places(app: &App, crew: &[u64]) -> Vec<usize> {
    let home = crate::home::places(app);
    let mut taken: Vec<usize> = Vec::new();
    for id in crew {
        let h = app.agents.iter().position(|a| a.id == *id).and_then(|i| home.get(i).copied()).unwrap_or(0) % 9;
        taken.push(if taken.contains(&h) { (0..9).find(|x| !taken.contains(x)).unwrap_or(h) } else { h });
    }
    taken
}

pub(crate) fn crew(p: &Project) -> Vec<u64> {
    std::iter::once(p.chief).chain(p.team.iter().map(|m| m.agent)).take(ROOMS).collect()
}

fn pose(app: &App, p: &Project, i: usize, line: &str) -> Pose {
    let id = app.agents[i].id;
    let now = crate::mail::now_secs();
    let just = p.items.iter().any(|x| x.st == St::Proven && x.by.contains(&id) && x.proof.as_ref().is_some_and(|f| now - f.at < 5));
    match p.jobs().find(|j| j.agent == id).map(|j| j.kind) {
        _ if just => Pose::Yay,
        Some(JobKind::Test(_)) => Pose::Read,
        Some(JobKind::Build(_)) => match crate::home::life_of(app, i).doing {
            Some(d) => crate::alive::pose_of(crate::birds::Act::Work, Some(d), None, false, app.house.eve),
            None => Pose::Build,
        },
        Some(JobKind::Talk) => Pose::Talk,
        Some(_) => Pose::Think,
        None if line.contains("for you") => Pose::Ask,
        None if p.state == State::Finished && id == p.chief => Pose::Yay,
        None if id == p.chief && p.state == State::Running => Pose::Think,
        None if p.state == State::Paused && app.house.eve > 0.6 => Pose::Sleep,
        None => Pose::Tea,
    }
}

/// Everyone in a project's house, the chief first. `apart`: the same bird
/// may be in two houses at once, each its own.
fn cast(app: &App, p: Option<&Project>, k: usize, apart: bool, site: &mut Site, who: &mut Vec<Who>) {
    let Some(p) = p else { return };
    site.of = p.counted();
    site.proven = if p.state.started() { p.proven() } else { 0 };
    site.done = p.state == State::Finished;
    let ids = crew(p);
    let rooms = places(app, &ids);
    for (n, id) in ids.iter().enumerate() {
        let Some(i) = app.agents.iter().position(|a| a.id == *id) else { continue };
        let a = &app.agents[i];
        let look = crate::alive::look_of(a.seed, a.palette, a.outfit.as_deref(), crate::home::place_of(app, i), &a.role);
        crate::alive::faces::note_look(a.seed, a.palette, look);
        site.rooms[n] = Some(crate::alive::world::RoomSpec { place: rooms[n], rug: look.c, lived: true });
        let wid = if apart { (1 << 62) | ((k as u64 + 1) << 48) | (a.id & 0xffff_ffff_ffff) } else { a.id };
        who.push(Who { id: wid, look, pose: pose(app, p, i, &doing(p, a.id)), room: k * ROOMS + n, name: a.name.clone(), away: false, shelf: 0, tray: false, web: false, blind: false });
    }
}

fn backdrop(ui: &Ui, app: &App, rect: Rect) {
    let qn = (app.house.eve * 14.0).round() / 14.0;
    let (w, h) = (rect.width(), rect.height());
    let sky = crate::canvas::layer("project-sky", format!("{w}x{h}:{qn}"), rect, |k| crate::house::sky_town(k, w, h, qn));
    let mut c = crate::canvas::Canvas::new();
    c.shapes.extend(sky.iter().cloned());
    crate::home::paint(&ui.painter_at(rect), c);
}

pub(crate) fn street(ui: &mut Ui, app: &App, st: &mut Page, shown: &[u64]) {
    let rect = ui.max_rect();
    let (_, resp) = ui.allocate_exact_size(rect.size(), Sense::hover());
    let names: Vec<String> = shown.iter().filter_map(|id| app.projects.get(*id)).map(|p| p.name.clone()).collect();
    named(ui, &resp, egui::WidgetType::Label, &if names.is_empty() { "An empty house".to_string() } else { format!("The street: {}", crate::mail::names_list(&names)) }, None);
    backdrop(ui, app, rect);
    let n = shown.len().max(1);
    let mut sites = vec![Site::default(); n];
    let mut who = Vec::new();
    for (k, id) in shown.iter().enumerate() {
        cast(app, app.projects.get(*id), k, true, &mut sites[k], &mut who);
    }
    let out = draw(ui, app, rect, "street", &sites, &who, spread(n, rect.size()));
    // a click on a house opens it, as its card does (the card is the one the
    // keyboard and VoiceOver use)
    for (k, id) in shown.iter().enumerate() {
        let r = out.rooms.iter().skip(k * ROOMS).take(ROOMS).fold(Rect::NOTHING, |a, b| a.union(*b)).intersect(rect);
        if !r.is_positive() {
            continue;
        }
        let resp = ui.interact(r, egui::Id::new(("project_house", *id)), crate::widgets::BLOCK);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.on_hover_text_at_pointer(names.get(k).cloned().unwrap_or_default()).clicked() {
            step_inside(st, *id);
        }
    }
}

/// The house beside a project's page (or the empty one beside the form).
pub(crate) fn house(ui: &mut Ui, app: &App, st: &mut Page) {
    let rect = ui.max_rect();
    let (_, resp) = ui.allocate_exact_size(rect.size(), Sense::hover());
    let p = if let View::One(id) = st.view { app.projects.get(id) } else { None };
    let caption = match p {
        None => "Your project gets a house of its own".to_string(),
        Some(p) if p.state == State::Finished => "Every tile is laid".into(),
        Some(p) if p.state.started() => format!("{} of {} parts of the roof are on", p.proven(), p.counted()),
        Some(p) if p.state == State::Plan => "They start when you say yes".into(),
        Some(p) => format!("{} moves in first", app.name_of(p.chief)),
    };
    named(ui, &resp, egui::WidgetType::Label, &caption, None);
    backdrop(ui, app, rect);
    let mut sites = [Site::default()];
    let mut who = Vec::new();
    cast(app, p, 0, false, &mut sites[0], &mut who);
    let out = draw(ui, app, rect, "project", &sites, &who, 13.0);
    let ids = p.map(crew).unwrap_or_default();
    // by lamplight the wall is too dim to read on, so the names get dark paper
    let late = app.house.eve > 0.35;
    let ink = if late { hx(0xf6efdc) } else { hx(0x1c2b2a) };
    for (k, b) in out.bands.iter().enumerate() {
        let big = (b.height() * 0.37).clamp(8.0, 19.0);
        let small = (b.height() * 0.34).clamp(7.0, 16.0);
        // a small house has room for the name alone; the line is in the list
        let alone = small < 10.0;
        let big = if alone { (b.height() * 0.5).max(9.0) } else { big };
        let small = if alone { big * 0.85 } else { small };
        let w = b.width() * 0.92;
        if late {
            ui.painter().rect_filled(b.shrink2(Vec2::new(3.0, 2.0)), 6.0, hx(0x143330));
        }
        let centred = |g: std::sync::Arc<egui::Galley>, y: f32, col: Color32| {
            let x = b.center().x - g.size().x / 2.0;
            ui.painter().galley(egui::pos2(x, y), g, col);
        };
        let Some((p, id)) = p.zip(ids.get(k).copied()).filter(|(_, id)| app.agent_by_id(*id).is_some()) else {
            let g = cut(ui, "Empty room", egui::FontId::new(small, strong_family()), if late { ink } else { hx(0x5d5542) }, w);
            let y = b.center().y - g.size().y / 2.0;
            centred(g, y, ink);
            continue;
        };
        let name = app.name_of(id);
        let line = if p.state == State::Plan { app.agent_by_id(id).map(|a| a.role.clone()).unwrap_or_default() } else { doing(p, id) };
        let hot = line.contains("for you");
        let col = if hot { hx(0x2a0f00) } else { ink };
        if hot {
            ui.painter().rect_filled(b.shrink2(Vec2::new(3.0, 2.0)), 6.0, hx(0xf26b1d));
        }
        let a = cut(ui, &name, egui::FontId::new(big, strong_family()), col, w);
        let l = cut(ui, &line, egui::FontId::proportional(small), col, w);
        let ah = a.size().y;
        if alone {
            centred(a, b.center().y - ah / 2.0, col);
        } else {
            let top = b.center().y - (ah + l.size().y) / 2.0;
            centred(a, top, col);
            centred(l, top + ah, col);
        }
        let room = out.rooms.get(k).copied().unwrap_or(*b).union(*b).intersect(rect);
        let resp = ui.interact(room, egui::Id::new(("project_room", id)), Sense::click());
        named(ui, &resp, egui::WidgetType::Button, &format!("{name}: {line}"), None);
        if resp.has_focus() {
            ui.painter().rect_stroke(room.shrink(2.0), 2.0, Stroke::new(3.0_f32, Color32::WHITE));
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.on_hover_text_at_pointer(&line).clicked() {
            st.sheet = Sheet::Bird(id);
        }
    }
    // the caption, on paper of its own
    let g = cut(ui, &caption, bold(16.0), CREAM(), rect.width() - 72.0);
    let r = Rect::from_center_size(egui::pos2(rect.center().x, rect.bottom() - 34.0), g.size() + Vec2::new(28.0, 16.0));
    ui.painter().rect_filled(r, 10.0, BG_PANEL());
    ui.painter().galley(r.center() - g.size() / 2.0, g, CREAM());
}

fn draw(ui: &mut Ui, app: &App, rect: Rect, key: &'static str, sites: &[Site], who: &[Who], gap: f32) -> Out {
    if crate::alive::usable() {
        crate::home::show_sites(ui, app, rect, key, sites, who, gap)
    } else {
        flat(ui, app, rect, sites, who)
    }
}

/// The same houses drawn flat.
fn flat(ui: &Ui, app: &App, rect: Rect, sites: &[Site], who: &[Who]) -> Out {
    let mut out = Out::default();
    let p = ui.painter_at(rect);
    let col = rect.width() / sites.len().max(1) as f32;
    let w = (col * 0.8).min(rect.height() * 0.93);
    let (rw, rh) = (w / 3.0, w / 3.0 * 0.74);
    let band = rh * 0.34;
    for (k, s) in sites.iter().enumerate() {
        let cx = rect.left() + col * (k as f32 + 0.5);
        let bottom = rect.bottom() - rect.height() * 0.14;
        let body = Rect::from_min_max(egui::pos2(cx - w / 2.0, bottom - 2.0 * (rh + band)), egui::pos2(cx + w / 2.0, bottom));
        p.rect_filled(body.expand(4.0), 2.0, hx(0xfff3dc));
        let (rt, over, t) = (rh * 0.72, w * 0.05, body.top() - 4.0);
        let lid = vec![egui::pos2(body.left() - over, t), egui::pos2(body.left() + w * 0.14, t - rt), egui::pos2(body.right() - w * 0.14, t - rt), egui::pos2(body.right() + over, t)];
        p.add(egui::Shape::convex_polygon(lid, hx(0xe6c594), Stroke::new(2.0_f32, hx(0xa8653a))));
        // tiles in rows from the eaves up, as many as are proven
        let (rows, per) = (5, 18);
        let on = if s.done { rows * per } else { site::tiles_on(s.proven, s.of) * rows * per / site::tiles_on(1, 1).max(1) };
        for n in 0..on {
            let (r, c) = (n / per, n % per);
            let f = (r as f32 + 0.5) / rows as f32;
            let half = (w / 2.0 + over) * (1.0 - f) + w * 0.36 * f;
            let x = cx - half + 2.0 * half * (c as f32 + 0.5) / per as f32;
            p.circle_filled(egui::pos2(x, t - rt * f), rt / rows as f32 * 0.52, hx(if (r + c) % 3 == 0 { 0xee5a42 } else { 0xc7311f }));
        }
        for i in 0..ROOMS {
            let r = Rect::from_min_size(egui::pos2(body.left() + rw * (i % 3) as f32, body.top() + (rh + band) * (i / 3) as f32), Vec2::new(rw, rh)).shrink(3.0);
            p.rect_filled(r, 2.0, hx(s.rooms[i].as_ref().map(|r| crate::alive::world::WALLS[r.place % 9]).unwrap_or(0xcfc3ad)));
            out.rooms.push(r);
            out.bands.push(Rect::from_min_size(egui::pos2(r.left(), r.bottom() + 3.0), Vec2::new(r.width(), band - 3.0)));
            let id = who.iter().find(|x| x.room == k * ROOMS + i).map(|x| x.id & 0xffff_ffff_ffff);
            if let Some(a) = app.agents.iter().find(|a| Some(a.id & 0xffff_ffff_ffff) == id) {
                crate::home::face(ui, Rect::from_center_size(r.center(), Vec2::splat(r.height() * 0.8)), a.seed, a.palette, false);
            }
        }
    }
    out
}
