//! The house's frame: the menu, the text panel on the left, the place on
//! the right, Home itself, and "Just watch". Every page lives in here: Home
//! and an agent's room and a group room put their text beside the scene;
//! Work and Library sit under a strip of it.

use crate::birds::{self, Act, Kind};
use crate::canvas::Canvas;
use crate::house::{self, Resident};
use crate::model::{App, SessionState, Tab_};
use crate::theme::{ts, AMBER, BG_CARD_HI, BG_LINE, BG_PANEL, CREAM, EMBER, FOG};
use egui::{Align, Color32, Layout, Rect, RichText, Sense, Vec2};

/// What the house remembers between frames (never saved).
#[derive(Default)]
pub struct HouseUi {
    /// Stepped into the selected agent's room (else Home shows the house).
    pub in_agent: bool,
    /// The agent's About page instead of its chat.
    pub about: bool,
    /// Just watch: the panels slide away.
    pub watch: bool,
    /// Evening, eased: 0 day, 1 evening.
    pub eve: f32,
    /// Letters in flight: from and to (agent ids), and how far (0 to 1).
    pub letters: Vec<(u64, u64, f32)>,
    /// Mail already seen, so each message flies once.
    pub seen_mail: std::collections::HashSet<u64>,
    /// When the scene last stepped (seconds, egui time).
    pub last: f64,
    /// Filter on Work's windows: an agent id.
    pub filter: Option<u64>,
    /// Rooms shows its list (else the selected room, which is where any
    /// "open this room" lands).
    pub room_list: bool,
    /// Where each agent's room was on screen when the house was last drawn.
    pub rooms_on_screen: std::collections::HashMap<u64, Rect>,
    /// Stepping into a room or back out to the house, while it moves.
    pub zoom: Option<Zoom>,
    /// What the scene showed last frame: the house (None) or a room. Unset
    /// while another page has the scene.
    pub was_in: Option<Option<u64>>,
    /// Pictures only: hold a zoom at this point.
    pub zoom_pin: Option<f32>,
    /// The work beside an agent's chat (what's open and the width are saved).
    pub side: crate::workside::WorkSide,
}

/// Stepping into a room, or back out: the room grows from its place in the
/// house to fill the scene, or shrinks back into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoom {
    pub agent: u64,
    pub start: f64,
    pub inward: bool,
}

#[cfg(test)]
mod zoom_tests {
    use super::*;

    /// Stepping into a room zooms for 350 ms and then stops; out again
    /// zooms back; Calm cuts straight across.
    #[test]
    fn stepping_in_zooms_briefly_and_calm_cuts_straight() {
        let mut app = App::demo();
        let id = app.agents[1].id;
        app.calm = false;
        app.house.in_agent = false;
        app.house.rooms_on_screen.insert(id, Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 80.0)));
        track_zoom(&mut app, 100.0);
        step_in(&mut app, 1);
        track_zoom(&mut app, 100.0);
        let (z, p) = zoom_at(&app, 100.1).expect("zooming");
        assert!(z.inward && z.agent == id && p > 0.0 && p < 1.0);
        assert!(zoom_at(&app, 100.0 + ZOOM_TIME + 0.01).is_none(), "done after 350 ms");
        app.house.in_agent = false;
        track_zoom(&mut app, 200.0);
        assert!(zoom_at(&app, 200.1).is_some_and(|(z, _)| !z.inward));
        app.calm = true;
        app.house.zoom = None;
        step_in(&mut app, 1);
        track_zoom(&mut app, 300.0);
        assert!(zoom_at(&app, 300.1).is_none(), "Calm cuts straight in");
    }
}

/// How long stepping in or out takes, in seconds.
pub const ZOOM_TIME: f64 = 0.35;

/// Start a zoom when the scene changes between the house and a room. Calm
/// and Reduce Motion cut straight across. The text panel never waits.
pub fn track_zoom(app: &mut App, now: f64) {
    let cur = if app.house.in_agent { app.agents.get(app.selected).map(|a| a.id) } else { None };
    if let Some(prev) = app.house.was_in {
        if prev != cur && !app.calm_now() {
            app.house.zoom = match (prev, cur) {
                (None, Some(id)) if app.house.rooms_on_screen.contains_key(&id) => Some(Zoom { agent: id, start: now, inward: true }),
                (Some(id), None) => Some(Zoom { agent: id, start: now, inward: false }),
                _ => None,
            };
        }
    }
    app.house.was_in = Some(cur);
}

/// The zoom under way and how far it has got (eased, 0 to 1).
pub fn zoom_at(app: &App, now: f64) -> Option<(Zoom, f32)> {
    let z = app.house.zoom?;
    if let Some(p) = app.house.zoom_pin {
        return Some((z, p));
    }
    let p = (now - z.start) / ZOOM_TIME;
    (0.0..1.0).contains(&p).then(|| (z, crate::canvas::ease(p as f32)))
}

fn lerp_rect(a: Rect, b: Rect, p: f32) -> Rect {
    Rect::from_min_max(a.min + (b.min - a.min) * p, a.max + (b.max - a.max) * p)
}

// ------------------------------------------------------------ who's where

/// What an agent is doing, as the house shows it. Only true things: the
/// wing goes up only when it needs the person, it works only while it runs.
pub fn act_of(app: &App, i: usize, needs: &[crate::work::Need]) -> Act {
    let a = &app.agents[i];
    if needs.iter().any(|n| n.agent == i) {
        return Act::Ask;
    }
    match a.session {
        SessionState::Working => Act::Work,
        SessionState::Stopped => Act::Rest,
        SessionState::Paused => Act::Rest,
        _ if a.waiting() > 0 => Act::Think,
        _ => Act::Rest,
    }
}

/// What the agent's room shows of its real day: what its engine is doing
/// now, the jobs it has finished, and a job that just ended.
pub fn life_of(app: &App, i: usize) -> crate::house::Life {
    let a = &app.agents[i];
    let running = app.runs.contains_key(&a.id) || a.session == SessionState::Working;
    crate::house::Life {
        doing: if running { app.activity.current(a.id) } else { None },
        shelf: a.jobs_done.unwrap_or_else(|| tally(app).get(&a.id).map_or(0, |t| t.with_cost)),
        moment: app.activity.moment(a.id, crate::activity::now()),
        tray: tally(app).get(&a.id).is_some_and(|t| t.latest.is_some()),
        web: a.web,
        stuck: app.is_stuck(i),
    }
}

/// Each agent's jobs, counted once per change to the cost list rather than
/// once a room a frame (a big workspace keeps thousands).
#[derive(Clone, Default)]
pub struct Tally {
    pub today: f64,
    pub any_today: bool,
    pub latest: Option<(Option<u64>, u64)>,
    pub with_cost: u32,
}

thread_local! {
    static TALLY: std::cell::RefCell<((usize, u64, i64), std::rc::Rc<std::collections::HashMap<u64, Tally>>)> = Default::default();
}

pub fn tally(app: &App) -> std::rc::Rc<std::collections::HashMap<u64, Tally>> {
    let today = crate::spend::today();
    let key = (app.job_costs.len(), app.job_costs.last().map_or(0, |j| j.job ^ j.msg.unwrap_or(0).rotate_left(17)), today);
    TALLY.with(|t| {
        let mut t = t.borrow_mut();
        if t.0 != key || (key.0 > 0 && t.1.is_empty()) {
            let mut m: std::collections::HashMap<u64, Tally> = Default::default();
            let mut seen = std::collections::HashSet::new();
            for j in &app.job_costs {
                let e = m.entry(j.agent_id).or_default();
                if j.day == today {
                    e.today += j.cost;
                    e.any_today = true;
                }
                if let Some(mid) = j.msg {
                    e.latest = Some((j.room, mid));
                }
                if seen.insert((j.agent_id, j.job)) {
                    e.with_cost += 1;
                }
            }
            *t = (key, std::rc::Rc::new(m));
        }
        t.1.clone()
    })
}

/// The agent's latest finished answer: in its chat (no room) or a room.
pub fn latest_result(app: &App, agent: u64) -> Option<(Option<u64>, u64)> {
    app.job_costs.iter().rev().find(|j| j.agent_id == agent && j.msg.is_some()).map(|j| (j.room, j.msg.unwrap_or(0)))
}

/// What spans of time read as, for the hover line.
fn span(secs: f64) -> String {
    match secs as u64 {
        0..=59 => "under a minute".into(),
        60..=119 => "1 minute".into(),
        s if s < 3600 => format!("{} minutes", s / 60),
        s if s < 7200 => "an hour".into(),
        s => format!("{} hours", s / 3600),
    }
}

/// One line for a room: what it is doing now, for how long, and what it has
/// cost today. The same words show on hover, on focus and to VoiceOver.
pub fn room_line(app: &App, i: usize, act: Act) -> String {
    let a = &app.agents[i];
    let now = crate::activity::now();
    let doing = if app.runs.contains_key(&a.id) || a.session == SessionState::Working {
        match (app.activity.current(a.id), app.activity.held_for(a.id, now)) {
            (Some(d), Some(t)) => format!("{} for {}", d.words(), span(t)),
            _ => "working".into(),
        }
    } else {
        act_words(act).to_string()
    };
    let t = tally(app);
    let (cost, any) = t.get(&a.id).map_or((0.0, false), |t| (t.today, t.any_today));
    let spent = if cost > 0.0 { format!("{} today", crate::spend::money(cost)) } else if any { "no cost today".into() } else { "nothing run today".into() };
    let jobs = match a.jobs_done.unwrap_or_else(|| t.get(&a.id).map_or(0, |t| t.with_cost)) {
        0 => String::new(),
        1 => " \u{b7} 1 job finished".into(),
        n => format!(" \u{b7} {n} jobs finished"),
    };
    format!("{} \u{b7} {doing} \u{b7} {spent}{jobs}", a.name)
}

/// Finished jobs out of the jobs in hand, when there are jobs to count.
pub fn progress(app: &App, i: usize) -> Option<f32> {
    let q = &app.agents[i].queue;
    if q.is_empty() {
        return None;
    }
    let done = q.iter().filter(|x| x.state == crate::model::QueueState::Done).count();
    Some(done as f32 / q.len() as f32)
}

/// The agent's room: what it chose, else a guess from its role. Each room
/// has one bird: a room already taken (by a choice, or by someone earlier
/// in the house) passes to the next free one.
pub fn place_of(app: &App, i: usize) -> usize {
    places(app)[i]
}

/// Every agent's room, no two living agents in the same one (while there
/// are rooms enough).
pub fn places(app: &App) -> Vec<usize> {
    let n = house::PLACES.len();
    let want = |i: usize| {
        let a = &app.agents[i];
        a.place.as_deref().and_then(house::place_index).unwrap_or_else(|| house::guess_place(&a.role, i)) % n
    };
    let mut out: Vec<usize> = (0..app.agents.len()).map(want).collect();
    let mut taken = [false; 16];
    let mut order: Vec<usize> = (0..app.agents.len()).filter(|i| !app.agents[*i].archived).collect();
    // chosen rooms first, then the pinned, then the rest in the house's order
    order.sort_by_key(|i| (app.agents[*i].place.is_none(), !app.agents[*i].pinned));
    for i in order {
        let w = out[i];
        if taken[w] && taken.iter().take(n).any(|t| !t) {
            let free = (1..n).map(|d| (w + d) % n).find(|p| !taken[*p]).unwrap_or(w);
            out[i] = free;
        }
        taken[out[i]] = true;
    }
    out
}

/// Everyone who lives in the house (not archived), pinned first, with the
/// agent index each one stands for.
pub fn residents(app: &App) -> (Vec<Resident>, Vec<usize>) {
    let needs = app.needs();
    let places = places(app);
    let mut idx: Vec<usize> = (0..app.agents.len()).filter(|i| !app.agents[*i].archived).collect();
    idx.sort_by_key(|i| !app.agents[*i].pinned);
    let rs = idx
        .iter()
        .map(|&i| {
            let a = &app.agents[i];
            Resident {
                name: a.name.clone(),
                kind: Kind::of(a.seed),
                plum: birds::plumage(a.palette),
                seed: a.seed,
                palette: a.palette,
                place: places[i],
                act: act_of(app, i, &needs),
                done: progress(app, i),
                id: (a.id % 97) as f32 * 0.37,
                paused: a.session == SessionState::Paused,
                life: life_of(app, i),
            }
        })
        .collect();
    (rs, idx)
}

/// What the agent is on right now, in a few words.
pub fn job_line(app: &App, i: usize) -> String {
    let a = &app.agents[i];
    if let Some(q) = a.queue.iter().find(|q| q.state == crate::model::QueueState::Running) {
        return crate::truncate(&q.text, 80);
    }
    if let Some(w) = app.limit_waiting(i).and_then(|q| q.wait.as_deref()) {
        return crate::secondop::capital(w);
    }
    if a.limit.held_day.is_some() {
        return "At its daily limit".into();
    }
    match a.session {
        SessionState::Paused => "Paused".into(),
        SessionState::Stopped => "Stopped".into(),
        _ if a.waiting() > 0 => format!("{} waiting to start", a.waiting()),
        _ => "Resting".into(),
    }
}

fn act_words(act: Act) -> &'static str {
    match act {
        Act::Work => "working",
        Act::Rest => "resting",
        Act::Think => "waiting",
        Act::Talk => "talking",
        Act::Ask => "needs you",
        Act::Idle => "off duty",
    }
}

// ------------------------------------------------------------ painting

/// Paint a canvas's shapes and words.
pub fn paint(p: &egui::Painter, c: Canvas) {
    let labels = c.labels;
    p.extend(c.shapes);
    for l in labels {
        let fam = if l.strong { crate::theme::strong_family() } else { egui::FontFamily::Proportional };
        let g = match l.max_w {
            Some(w) => {
                let mut job = egui::text::LayoutJob::simple_singleline(l.text, egui::FontId::new(l.size, fam), l.color);
                job.wrap = egui::text::TextWrapping { max_width: w.max(8.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
                p.layout_job(job)
            }
            None => p.layout_no_wrap(l.text, egui::FontId::new(l.size, fam), l.color),
        };
        if let Some(paper) = l.tag {
            let r = Rect::from_min_size(l.at, Vec2::new(g.size().x + 16.0, (l.size * 1.65).max(23.0)));
            p.rect_filled(r, egui::Rounding::same(5.0), paper);
            p.galley(egui::pos2(r.min.x + 8.0, r.center().y - g.size().y / 2.0), g, l.color);
        } else {
            let r = l.align.anchor_size(l.at, g.size());
            p.galley(r.min, g, l.color);
        }
    }
}

/// A round face: the bird's head and shoulders.
/// The 3D bird's face, made once, on a soft disc of its colour. False
/// where 3D isn't working or the picture isn't made yet.
pub fn face_3d(p: &egui::Painter, rect: Rect, seed: u64, palette: usize, resting: bool) -> bool {
    if !crate::alive::usable() {
        return false;
    }
    let d = rect.width().min(rect.height());
    let Some(tex) = crate::alive::faces::face(p.ctx(), seed, palette, resting, d) else { return false };
    let c = rect.center();
    let (_, _, belly) = birds::PLUMAGE[palette % birds::PLUMAGE.len()];
    p.circle_filled(c, d * 0.5, crate::canvas::hx(belly).gamma_multiply(0.55));
    // the picture cut to a circle: a fan of triangles over it
    let mut mesh = egui::Mesh::with_texture(tex.id());
    let r = d * 0.5;
    mesh.vertices.push(egui::epaint::Vertex { pos: c, uv: egui::pos2(0.5, 0.5), color: Color32::WHITE });
    let n = 40;
    for k in 0..=n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        let (sn, cs) = a.sin_cos();
        mesh.vertices.push(egui::epaint::Vertex { pos: egui::pos2(c.x + cs * r, c.y + sn * r), uv: egui::pos2(0.5 + cs * 0.5, 0.5 + sn * 0.5), color: Color32::WHITE });
        if k > 0 {
            mesh.indices.extend_from_slice(&[0, k as u32, k as u32 + 1]);
        }
    }
    p.add(egui::Shape::mesh(mesh));
    true
}

pub fn face(ui: &egui::Ui, rect: Rect, seed: u64, palette: usize, resting: bool) {
    // a face out of sight (scrolled away in a long list) costs nothing
    if !ui.is_rect_visible(rect) {
        return;
    }
    let d = rect.width().min(rect.height());
    if face_3d(ui.painter(), rect, seed, palette, resting) {
        return;
    }
    // faces don't move: drawn once for each bird and size, then reused
    let key = format!("face:{seed}:{palette}:{resting}:{d:.1}");
    let shapes = crate::canvas::layer(&key, String::new(), rect, |k| {
        birds::face(k, rect.width() * 0.5, rect.height() * 0.5, d, Kind::of(seed), birds::plumage(palette), if resting { Act::Rest } else { Act::Talk }, 1.0, 1.1);
    });
    let mut c = Canvas::new();
    c.shapes.extend(shapes.iter().cloned());
    paint(ui.painter(), c);
}

/// The scene's clock: the same for every scene this frame, still under
/// Calm or Reduce Motion.
fn scene_time(ui: &egui::Ui, app: &App) -> f32 {
    if app.calm_now() {
        4.0
    } else {
        (ui.input(|i| i.time) % 100_000.0) as f32
    }
}

/// Ask for the next frame only as often as the house needs: 20 a second
/// while someone moves, twice a second at rest; when another app is in
/// front, 8 and once a second; none while the window is minimised, and
/// none at all under Calm.
pub fn pace_ms(lively: bool, focused: bool) -> u64 {
    match (lively, focused) {
        (true, true) => 50,
        (true, false) => 125,
        (false, true) => 500,
        (false, false) => 1000,
    }
}

fn pace(ui: &egui::Ui, app: &App, lively: bool) {
    if app.calm_now() || ui.input(|i| i.viewport().minimized == Some(true)) || !crate::alive::window_visible() {
        return;
    }
    let focused = ui.input(|i| i.viewport().focused != Some(false));
    let ms = pace_ms(lively, focused);
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(ms));
}

/// Ease the evening in or out, once a frame for every page (the windows on
/// Work and the shelves in Library follow it as the house does).
pub fn ease_evening(ctx: &egui::Context, app: &mut App) {
    let now = ctx.input(|i| i.time);
    let dt = ((now - app.house.last) as f32).clamp(0.0, 0.1);
    let want = evening_target(app);
    // the first frame starts where it should be, without easing in
    let first = app.house.last == 0.0;
    app.house.last = now;
    if app.calm_now() || first {
        app.house.eve = want;
    } else if (app.house.eve - want).abs() > 0.001 {
        app.house.eve = (app.house.eve + (want - app.house.eve).signum() * dt * 0.9).clamp(0.0, 1.0);
        ctx.request_repaint();
    }
}

/// How far into evening the scene should be. "By the clock" follows the
/// sky through the day; Day and Evening (and the Mac's choice) stay fixed.
pub fn evening_target(app: &App) -> f32 {
    if app.appearance == crate::theme::Appearance::Clock {
        crate::daylight::sky_at(crate::daylight::minutes_now()).night
    } else if crate::theme::is_dark() {
        1.0
    } else {
        0.0
    }
}

/// The light and season the scene is drawn in, right now.
pub fn sky_now(app: &App) -> house::Weather {
    let season = if app.seasons { crate::daylight::season_of(crate::daylight::month_now()) } else { Default::default() };
    if app.appearance != crate::theme::Appearance::Clock {
        return house::Weather { season, warm: 0.0, sun: None };
    }
    let min = crate::daylight::minutes_now();
    let h = min / 60.0;
    // the sun crosses from 06:00 to 21:00, the moon through the night
    let sun = if (6.0..21.0).contains(&h) { (h - 6.0) / 15.0 } else { (h - 21.0).rem_euclid(24.0) / 9.0 };
    house::Weather { season, warm: crate::daylight::sky_at(min).warm, sun: Some(sun) }
}

/// Move letters along, and start a letter for each new
/// message between agents.
fn step(ui: &egui::Ui, app: &mut App) {
    let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
    let fresh: Vec<(u64, u64, u64)> = app.mail_jobs.iter().filter(|(q, _)| !app.house.seen_mail.contains(q)).map(|(q, m)| (*q, m.from, m.to)).collect();
    for (q, from, to) in fresh {
        app.house.seen_mail.insert(q);
        if app.house.letters.len() < 3 && from != to {
            app.house.letters.push((from, to, 0.0));
        }
    }
    let calm = app.calm_now();
    for l in app.house.letters.iter_mut() {
        l.2 += if calm { 1.0 } else { dt / 3.6 };
    }
    app.house.letters.retain(|l| l.2 < 1.0);
}

/// The scene in words, for VoiceOver and anyone who can't see it.
fn describe(rs: &[Resident]) -> String {
    if rs.is_empty() {
        return "The house is empty. Nobody has moved in yet.".into();
    }
    let mut parts: Vec<String> = Vec::new();
    for r in rs {
        parts.push(format!("{} is {} in the {}", r.name, act_words(r.act), house::PLACES[r.place % 9].1.to_lowercase()));
    }
    let smoke = house::smoke_puffs(rs);
    format!("The house. {}. {} at work.", parts.join("; "), if smoke == 0 { "Nobody".to_string() } else { smoke.to_string() })
}

/// Home's scene: the whole house, scrolling past three floors. A click on a
/// room steps into it.
fn home_scene(ui: &mut egui::Ui, app: &mut App) {
    if crate::alive::usable() && !app.shift_setup.open && shift_progress(app).is_none() && !app.agents.is_empty() {
        return home_scene_3d(ui, app);
    }
    step(ui, app);
    let (rs, idx) = residents(app);
    let t = scene_time(ui, app);
    let view = ui.max_rect();
    // the night shift's panel: the house at evening, the moon on its arc
    let (shift, nq) = if app.shift_setup.open {
        let m = crate::nightshift_ui::scene_moon(app);
        (m, if m.is_some() { 1.0 } else { app.house.eve })
    } else {
        (shift_progress(app), app.house.eve)
    };
    let l = house::house_layout(view.width(), view.height(), rs.len(), shift.is_some());
    let sel = if app.house.in_agent { idx.iter().position(|i| *i == app.selected) } else { None };
    let letter = app.house.letters.first().and_then(|(f, to, p)| {
        let from = idx.iter().position(|i| app.agents[*i].id == *f)?;
        let to = idx.iter().position(|i| app.agents[*i].id == *to)?;
        Some(house::Letter { from, to, p: *p })
    });
    let lively = rs.iter().any(|r| r.act != Act::Rest) || letter.is_some() || (app.house.eve - evening_target(app)).abs() > 0.001;
    let words = if app.appearance == crate::theme::Appearance::Clock {
        format!("{} It is {} at the house.", describe(&rs), crate::daylight::part_of_day(crate::daylight::minutes_now()))
    } else {
        describe(&rs)
    };
    let mut open = None;
    egui::ScrollArea::vertical().drag_to_scroll(false).id_salt("house_scroll").auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded).show(ui, |ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(view.width(), l.height), Sense::hover());
        crate::widgets::named(ui, &resp, egui::WidgetType::Label, &words, None);
        let mut c = Canvas::new();
        let hits = house::home(&mut c, rect, view.height(), &house::HomeScene { residents: &rs, min_rooms: 0, t, nq, sel, letter, shift, visible: ui.clip_rect(), weather: sky_now(app) });
        // stepping back out: the room shrinks back into its place
        app.house.rooms_on_screen = hits.iter().map(|(r, i)| (app.agents[idx[*i]].id, *r)).collect();
        if let Some((z, p)) = zoom_at(app, crate::activity::now()).filter(|(z, _)| !z.inward) {
            if let (Some(to), Some(i)) = (app.house.rooms_on_screen.get(&z.agent).copied(), app.agents.iter().position(|a| a.id == z.agent)) {
                let r = resident_of(app, i, &app.needs());
                let at = lerp_rect(view, to, p);
                let a0 = c.alpha();
                c.set_alpha(a0 * (1.0 - p * p));
                house::agent_room_as(&mut c, "house-room-zoom", at, &r, t, nq);
                c.set_alpha(a0);
                ui.ctx().request_repaint();
            }
        }
        paint(&ui.painter_at(rect), c);
        for (r, i) in hits {
            let a = &app.agents[idx[i]];
            let resp = ui.interact(r, egui::Id::new(("room", a.id)), Sense::click());
            let line = room_line(app, idx[i], rs[i].act);
            let name = format!("{}. {}. Open", line, house::PLACES[rs[i].place % 9].1);
            crate::widgets::named(ui, &resp, egui::WidgetType::Button, &name, None);
            if resp.has_focus() {
                ui.painter().rect_stroke(r.shrink(2.0), 2.0, egui::Stroke::new(3.0_f32, Color32::WHITE));
            }
            let resp = resp.on_hover_text_at_pointer(&line);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && !just_focused(ui) {
                open = Some(idx[i]);
            }
            let ai = idx[i];
            resp.context_menu(|ui| {
                if let Some(act) = crate::shell::agent_menu(ui, &app.agents[ai]) {
                    crate::shell::run_agent_action(app, ai, act);
                    ui.close_menu();
                }
            });
        }
    });
    if let Some(i) = open {
        step_in(app, i);
    }
    pace(ui, app, lively);
}

// ------------------------------------------------------------ the visit

/// The bird of the agent with the oldest question flies out of its room,
/// stands on the orange card and waves, and flies home once it's answered:
/// a hop for yes, quietly for no. The card's words and buttons stay clear,
/// and answering never waits for the flight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visit {
    pub agent: u64,
    msg: u64,
    back: bool,
    at: f64,
    from: Rect,
    yes: Option<bool>,
}

thread_local! {
    static VISIT: std::cell::Cell<Option<Visit>> = const { std::cell::Cell::new(None) };
    static VISIT_CARD: std::cell::Cell<Option<(Rect, f64)>> = const { std::cell::Cell::new(None) };
    static VISIT_ANSWER: std::cell::Cell<Option<(u64, bool)>> = const { std::cell::Cell::new(None) };
}

pub fn visiting() -> Option<Visit> {
    VISIT.with(|v| v.get())
}

const FLY: f64 = 0.9;
const HOP: f64 = 0.7;
/// The flying bird's own small view, in points.
const VISIT_W: f32 = 170.0;
const VISIT_H: f32 = 150.0;
/// How tall the bird stands on the card, in points.
const ON_CARD: f32 = 74.0;

/// Where the bird's feet go on the card: its top edge, near the right end,
/// where it covers no words.
pub fn card_spot(card: Rect) -> egui::Pos2 {
    egui::pos2(card.right() - VISIT_W * 0.5, card.top() + 3.0)
}

/// Where the bird is (feet) and how tall, `u` of the way from its room to
/// the card, on a raised arc.
pub fn flight_at(from: Rect, card: Rect, u: f32) -> (egui::Pos2, f32) {
    let u = u.clamp(0.0, 1.0);
    let e = u * u * (3.0 - 2.0 * u);
    let a = egui::pos2(from.center().x, from.bottom() - from.height() * 0.06);
    let b = card_spot(card);
    let lift = (u * std::f32::consts::PI).sin() * 110.0;
    let p = egui::pos2(a.x + (b.x - a.x) * e, a.y + (b.y - a.y) * e - lift);
    let h0 = (from.height() * 0.75).min(VISIT_H * 0.95);
    (p, h0 + (ON_CARD - h0) * e)
}

/// Step the visit and draw the visiting bird over the page.
fn card_visit(ui: &mut egui::Ui, app: &App, who: &[crate::alive::Who], out: &crate::alive::Out, needs: &[crate::work::Need], t: f32) {
    let now = ui.input(|i| i.time);
    let calm = app.calm_now();
    let card = VISIT_CARD.with(|c| c.get()).filter(|(_, at)| now - at < 0.5).map(|(r, _)| r);
    let first = needs.first().map(|n| (app.agents[n.agent].id, n.msg));
    let mut v = visiting();
    match (v, first) {
        (None, Some((agent, msg))) => {
            if let (Some(_), Some(k)) = (card, who.iter().position(|w| w.id == agent)) {
                if let Some(from) = out.birds.get(k).filter(|b| b.is_positive()) {
                    v = Some(Visit { agent, msg, back: false, at: if calm { now - FLY } else { now }, from: *from, yes: None });
                }
            }
        }
        (Some(cur), f) if !cur.back && f != Some((cur.agent, cur.msg)) => {
            let yes = VISIT_ANSWER.with(|a| a.take()).filter(|(a, _)| *a == cur.agent).map(|(_, y)| y);
            v = Some(Visit { back: true, at: now, yes, ..cur });
        }
        _ => {}
    }
    if let Some(cur) = v {
        let hop = if cur.yes == Some(true) { HOP } else { 0.0 };
        if cur.back && (calm || now - cur.at > hop + FLY) {
            v = None;
        }
    }
    VISIT.with(|c| c.set(v));
    let (Some(cur), Some(card)) = (v, card) else { return };
    let Some(w) = who.iter().find(|w| w.id == cur.agent) else { return };
    // where it is, what it's doing
    let el = (now - cur.at) as f32;
    let hop = if cur.yes == Some(true) { HOP as f32 } else { 0.0 };
    let (u, pose) = if !cur.back {
        if el < FLY as f32 {
            (el / FLY as f32, crate::alive::bird::Pose::Fly)
        } else {
            (1.0, crate::alive::bird::Pose::Ask)
        }
    } else if el < hop {
        (1.0, crate::alive::bird::Pose::Yay)
    } else {
        (1.0 - (el - hop) / FLY as f32, crate::alive::bird::Pose::Fly)
    };
    let (feet, tall) = flight_at(cur.from, card, u);
    let min = egui::pos2(feet.x - VISIT_W / 2.0, feet.y - VISIT_H);
    let rect = Rect::from_min_size(min, Vec2::new(VISIT_W, VISIT_H));
    let mut solo = w.clone();
    solo.away = false;
    solo.pose = pose;
    solo.room = 0;
    let solo = [solo];
    let input = crate::alive::In {
        key: "visit",
        rooms: &[],
        sites: &[],
        who: &solo,
        shot: crate::alive::Shot::Solo { fill: (tall / VISIT_H).clamp(0.1, 0.95) },
        eve: app.house.eve,
        season: Default::default(),
        t,
        dt: ui.input(|i| i.stable_dt).clamp(0.0, 0.1),
        still: calm,
        gentle: false,
        pointer: ui.input(|i| i.pointer.hover_pos()),
        clicked: None,
    };
    egui::Area::new(egui::Id::new("visit-bird")).order(egui::Order::Foreground).fixed_pos(min).interactable(false).show(ui.ctx(), |ui| {
        crate::alive::show(ui, rect, ui.ctx().screen_rect(), &input);
    });
}

thread_local! {
    /// How far down the 3D house is scrolled, in floors.
    static SCROLL: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// Home's scene in 3D: the whole house, three floors and the roof in view,
/// scrolling down past nine agents. A click on a room steps into it.
fn home_scene_3d(ui: &mut egui::Ui, app: &mut App) {
    step(ui, app);
    let (rs, _) = residents(app);
    let t = scene_time(ui, app);
    let rect = ui.max_rect();
    let (_, resp) = ui.allocate_exact_size(rect.size(), Sense::hover());
    let words = if app.appearance == crate::theme::Appearance::Clock {
        format!("{} It is {} at the house.", describe(&rs), crate::daylight::part_of_day(crate::daylight::minutes_now()))
    } else {
        describe(&rs)
    };
    crate::widgets::named(ui, &resp, egui::WidgetType::Label, &words, None);
    let qn = (app.house.eve * 14.0).round() / 14.0;
    let (w, h) = (rect.width(), rect.height());
    let mut c = Canvas::new();
    let season = if app.seasons { crate::daylight::season_of(crate::daylight::month_now()) } else { Default::default() };
    let sky = crate::canvas::layer("house-sky-3d", format!("{w}x{h}:{qn}:{season:?}"), rect, |k| {
        house::sky_town(k, w, h, qn);
        house::season_trees(k, w, h, qn, season);
    });
    c.shapes.extend(sky.iter().cloned());
    paint(&ui.painter_at(rect), c);
    let needs = app.needs();
    let (rooms, who, idx) = alive_cast(app, &needs);
    let floors = crate::alive::world::floors_for(rooms.len()) as f32;
    let most = (floors - 3.0).max(0.0);
    let mut scroll = SCROLL.with(|s| s.get()).min(most);
    if resp.hovered() || ui.rect_contains_pointer(rect) {
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        scroll = (scroll - dy / (h / 3.4)).clamp(0.0, most);
    }
    SCROLL.with(|s| s.set(scroll));
    // just back from an agent's page: start close on its room and pull back
    if let Some((z, _)) = zoom_at(app, crate::activity::now()).filter(|(z, _)| !z.inward) {
        if OUT_FROM.with(|c| c.replace(z.start)) != z.start {
            if let Some(k) = idx.iter().position(|i| app.agents.get(*i).is_some_and(|a| a.id == z.agent)) {
                crate::alive::come_out_of("home", k);
            }
        }
    }
    let out = show_alive(ui, app, rect, &rooms, &who, crate::alive::Shot::House { scroll }, t);
    alive_plates(ui, app, &who, &out, None);
    card_visit(ui, app, &who, &out, &needs, t);
    for (k, w) in who.iter().enumerate() {
        // away (flying to its card): the sign stays on its room, by the floor
        let spot = out.birds.get(k).copied().filter(|b| b.is_positive()).or_else(|| out.rooms.get(w.room).map(|r| Rect::from_center_size(egui::pos2(r.center().x, r.bottom() - 40.0), Vec2::new(40.0, 40.0))));
        if let Some(b) = spot {
            crate::showme_ui::bird_sign(ui, app, w.id, b);
        }
    }
    app.house.rooms_on_screen = out.rooms.iter().enumerate().filter_map(|(k, r)| idx.get(k).map(|i| (app.agents[*i].id, *r))).collect();
    let mut open = None;
    for (k, r) in out.rooms.iter().enumerate() {
        let Some(&ai) = idx.get(k) else { continue };
        let r = r.intersect(rect);
        if !r.is_positive() {
            continue;
        }
        let a = &app.agents[ai];
        let resp = ui.interact(r, egui::Id::new(("room", a.id)), Sense::click());
        let line = room_line(app, ai, rs[k].act);
        let name = format!("{}. {}. Open", line, house::PLACES[rs[k].place % 9].1);
        crate::widgets::named(ui, &resp, egui::WidgetType::Button, &name, None);
        if resp.has_focus() {
            ui.painter().rect_stroke(r.shrink(2.0), 2.0, egui::Stroke::new(3.0_f32, Color32::WHITE));
        }
        let resp = resp.on_hover_text_at_pointer(&line);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !just_focused(ui) {
            open = Some(ai);
        }
        resp.context_menu(|ui| {
            if let Some(act) = crate::shell::agent_menu(ui, &app.agents[ai]) {
                crate::shell::run_agent_action(app, ai, act);
                ui.close_menu();
            }
        });
    }
    if let Some(i) = open {
        step_in(app, i);
    }
    pace_alive(ui, app, !app.calm_now());
}

thread_local! {
    /// The pull-back out of a room already begun (its start time).
    static OUT_FROM: std::cell::Cell<f64> = const { std::cell::Cell::new(f64::MIN) };
    static FOCUSED_AT: std::cell::Cell<f64> = const { std::cell::Cell::new(f64::MIN) };
    static WAS_FOCUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// The window came to the front a moment ago: a click now was the one that
/// brought it, not a choice of room. Only rooms in the house ask this; the
/// text box, Allow and every other control take that click as usual.
fn just_focused(ui: &egui::Ui) -> bool {
    let now = ui.input(|i| i.time);
    FOCUSED_AT.with(|c| now - c.get() < 0.25)
}

/// From an agent's page back to the whole house.
pub fn back_to_house(app: &mut App) {
    app.tab = Tab_::Agents;
    app.house.in_agent = false;
    app.house.about = false;
}

/// Step into an agent's room.
pub fn step_in(app: &mut App, i: usize) {
    app.tab = Tab_::Agents;
    app.selected = i;
    app.agents[i].unread = 0;
    app.house.in_agent = true;
    app.house.about = false;
    app.house.watch = false;
}

/// The night shift's progress, 0 at its start and 1 at its deadline, while
/// one runs.
pub fn shift_progress(app: &App) -> Option<f32> {
    crate::nightshift::moon(app)
}

/// One agent's room, filling the right side.
fn agent_scene(ui: &mut egui::Ui, app: &mut App) {
    step(ui, app);
    let Some(i) = (app.selected < app.agents.len()).then_some(app.selected) else { return };
    let needs = app.needs();
    let a = &app.agents[i];
    let r = resident_of(app, i, &needs);
    let rect = ui.max_rect();
    let (_, resp) = ui.allocate_exact_size(rect.size(), Sense::hover());
    let words = format!("{}'s {}. {}.", a.name, house::PLACES[r.place % 9].1.to_lowercase(), room_line(app, i, r.act));
    crate::widgets::named(ui, &resp, egui::WidgetType::Label, &words, None);
    let mut c = Canvas::new();
    let t = scene_time(ui, app);
    if crate::alive::usable() {
        // the room in 3D: the camera comes in close on the agent's room
        let qn = (app.house.eve * 14.0).round() / 14.0;
        let (w, h) = (rect.width(), rect.height());
        let season = if app.seasons { crate::daylight::season_of(crate::daylight::month_now()) } else { Default::default() };
    let sky = crate::canvas::layer("house-sky-3d", format!("{w}x{h}:{qn}:{season:?}"), rect, |k| {
        house::sky_town(k, w, h, qn);
        house::season_trees(k, w, h, qn, season);
    });
        c.shapes.extend(sky.iter().cloned());
        paint(&ui.painter_at(rect), c);
        // only this agent: its own room alone, no other room or bird
        let (rooms, who, idx) = alive_cast(app, &needs);
        let at = idx.iter().position(|k| *k == i).unwrap_or(0);
        let (Some(room), Some(me)) = (rooms.get(at).cloned(), who.iter().find(|w| w.room == at).cloned()) else { return };
        let me = crate::alive::Who { room: 0, ..me };
        let out = show_alive(ui, app, rect, std::slice::from_ref(&room), std::slice::from_ref(&me), crate::alive::Shot::Inside, t);
        alive_things(ui, app, i, &out);
        if let Some(b) = out.birds.first() {
            crate::showme_ui::bird_sign(ui, app, me.id, *b);
        }
        let moving = !app.calm_now();
        pace_alive(ui, app, moving);
        return;
    }
    let zoom = zoom_at(app, crate::activity::now()).filter(|(z, _)| z.inward && z.agent == a.id);
    match zoom.and_then(|(z, p)| app.house.rooms_on_screen.get(&z.agent).map(|from| (*from, p))) {
        Some((from, p)) => {
            // stepping in: the room comes forward out of the house
            let qn = (app.house.eve * 14.0).round() / 14.0;
            let (w, h) = (rect.width(), rect.height());
            let sky = crate::canvas::layer("house-sky-zoom", format!("{w}x{h}:{qn}"), rect, |k| house::sky_town(k, w, h, qn));
            c.shapes.extend(sky.iter().cloned());
            let to = lerp_rect(from, rect, p);
            c.bx(to.min.x - 8.0, to.min.y - 8.0, to.width() + 16.0, to.height() + 16.0, 3.0, crate::canvas::mix(crate::canvas::hx(0xf4efe2), crate::canvas::hx(0xc9b79c), app.house.eve));
            house::agent_room_as(&mut c, "house-room-zoom", to, &r, t, app.house.eve);
            ui.ctx().request_repaint();
        }
        None => house::agent_room(&mut c, rect, &r, t, app.house.eve),
    }
    paint(&ui.painter_at(rect), c);
    if zoom.is_none() {
        room_things(ui, app, i, &r, rect);
    }
    let moving = r.act != Act::Rest || r.life.doing.is_some() || r.life.moment.is_some();
    pace(ui, app, moving);
}

// ------------------------------------------------------------ 3D

/// Tell the small faces how each agent's bird looks (once a frame).
pub fn note_looks(app: &App) {
    if !crate::alive::usable() {
        return;
    }
    for (i, a) in app.agents.iter().enumerate() {
        let look = crate::alive::look_of(a.seed, a.palette, a.outfit.as_deref(), place_of(app, i), &a.role);
        crate::alive::faces::note_look(a.seed, a.palette, look);
    }
}

/// The house as the 3D scene needs it: one room per resident (in the
/// house's order), each bird's look and pose, and the agent index of each.
pub fn alive_cast(app: &App, needs: &[crate::work::Need]) -> (Vec<crate::alive::world::RoomSpec>, Vec<crate::alive::Who>, Vec<usize>) {
    let (rs, idx) = residents(app);
    let _ = needs;
    let mut rooms = Vec::new();
    let mut who = Vec::new();
    for (k, r) in rs.iter().enumerate() {
        let a = &app.agents[idx[k]];
        let look = crate::alive::look_of(a.seed, a.palette, a.outfit.as_deref(), r.place, &a.role);
        crate::alive::faces::note_look(a.seed, a.palette, look);
        rooms.push(crate::alive::world::RoomSpec { place: r.place % 9, rug: look.c, lived: true });
        let pose = crate::alive::pose_of(r.act, r.life.doing, r.life.moment.map(|m| m.0), r.paused, app.house.eve);
        let away = visiting().is_some_and(|v| v.agent == a.id);
        who.push(crate::alive::Who { id: a.id, look, pose, room: k, name: a.name.clone(), away, shelf: r.life.shelf, tray: r.life.tray, web: r.life.web, blind: app.writing_blind(a.id) });
    }
    // the rest of the top floor: empty rooms, lights off, waiting for someone
    let used: Vec<usize> = rooms.iter().map(|r| r.place).collect();
    let mut spare = (0..9).filter(|p| !used.contains(p));
    while rooms.len() % 3 != 0 || rooms.is_empty() {
        let place = spare.next().unwrap_or(rooms.len() % 9);
        rooms.push(crate::alive::world::RoomSpec { place, rug: 0xffffff, lived: false });
    }
    (rooms, who, idx)
}

/// Draw the 3D scene into `rect`.
pub fn show_alive(ui: &mut egui::Ui, app: &App, rect: Rect, rooms: &[crate::alive::world::RoomSpec], who: &[crate::alive::Who], shot: crate::alive::Shot, t: f32) -> crate::alive::Out {
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let clicked = ui.input(|i| if i.pointer.primary_clicked() { i.pointer.interact_pos() } else { None });
    let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
    let key = match shot {
        crate::alive::Shot::House { .. } => "home",
        crate::alive::Shot::Room(_) => "room",
        crate::alive::Shot::Solo { .. } => "solo",
        crate::alive::Shot::Table => "table",
        crate::alive::Shot::Inside => "inside",
        crate::alive::Shot::Sites { .. } => "sites",
    };
    let season = if app.seasons { crate::daylight::season_of(crate::daylight::month_now()) } else { Default::default() };
    // Calm holds the birds in their poses, but they still breathe, blink and
    // glance on the real clock; only the Mac's Reduce Motion stops that
    let gentle = gentle_calm(app);
    let t = if gentle { (ui.input(|i| i.time) % 100_000.0) as f32 } else { t };
    let input = crate::alive::In { key, rooms, who, sites: &[], shot, eve: app.house.eve, season, t, dt, still: app.calm_now(), gentle, pointer, clicked };
    let clip = ui.clip_rect().intersect(rect);
    let out = crate::alive::show(ui, rect, clip, &input);
    crate::alive::note_cpu(out.cpu_ms);
    out
}

/// Project houses instead of the home, `gap` apart.
pub fn show_sites(ui: &mut egui::Ui, app: &App, rect: Rect, key: &'static str, sites: &[crate::alive::site::Site], who: &[crate::alive::Who], gap: f32) -> crate::alive::Out {
    let t = scene_time(ui, app);
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let clicked = ui.input(|i| if i.pointer.primary_clicked() { i.pointer.interact_pos() } else { None });
    let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
    let season = if app.seasons { crate::daylight::season_of(crate::daylight::month_now()) } else { Default::default() };
    let gentle = gentle_calm(app);
    let t = if gentle { (ui.input(|i| i.time) % 100_000.0) as f32 } else { t };
    let input = crate::alive::In { key, rooms: &[], sites, who, shot: crate::alive::Shot::Sites { gap }, eve: app.house.eve, season, t, dt, still: app.calm_now(), gentle, pointer, clicked };
    let clip = ui.clip_rect().intersect(rect);
    let out = crate::alive::show(ui, rect, clip, &input);
    crate::alive::note_cpu(out.cpu_ms);
    pace_alive(ui, app, !app.calm_now());
    out
}

/// The name plates over the rooms (not over the one stepped into).
fn alive_plates(ui: &egui::Ui, app: &App, who: &[crate::alive::Who], out: &crate::alive::Out, skip: Option<usize>) {
    let p = ui.painter();
    for w in who {
        if Some(w.room) == skip {
            continue;
        }
        let Some((at, h)) = out.plates.get(w.room) else { continue };
        let size = (h * 0.55).clamp(9.0, 22.0);
        let g = p.layout_no_wrap(w.name.clone(), egui::FontId::new(size, crate::theme::strong_family()), crate::canvas::hx(0x1c2b2a));
        let r = Rect::from_min_size(*at, Vec2::new(g.size().x + size * 1.4, *h));
        p.rect_filled(r, egui::Rounding::same(size * 0.4), crate::canvas::hx(0xfffaf0));
        p.galley(egui::pos2(r.min.x + size * 0.7, r.center().y - g.size().y / 2.0), g, crate::canvas::hx(0x1c2b2a));
    }
    let _ = app;
}

/// The 3D house asks for frames: 30 a second while something moves and the
/// window is in front, 10 when calm or behind another app, none when
/// minimised or under Calm.
/// Calm motion on, but not the Mac's Reduce Motion: the gentle kind.
pub fn gentle_calm(app: &App) -> bool {
    app.calm && !crate::theme::mac_reduces_motion()
}

fn pace_alive(ui: &egui::Ui, app: &App, moving: bool) {
    let gentle = gentle_calm(app);
    if (app.calm_now() && !gentle) || ui.input(|i| i.viewport().minimized == Some(true)) || !crate::alive::window_visible() {
        return;
    }
    let focused = ui.input(|i| i.viewport().focused != Some(false)) || crate::perf::front();
    // under Calm a slow breath needs only a few frames a second
    let ms = if gentle { 125.0 } else if moving && focused { 33.3 } else { 100.0 };
    // egui takes its predicted frame time off a delay: put it back, so 30 a
    // second is 30 and not 60
    let predicted = ui.input(|i| i.predicted_dt) as f64 * 1000.0;
    ui.ctx().request_repaint_after(std::time::Duration::from_micros(((ms + predicted) * 1000.0) as u64));
}

/// The shelf, the tray and the window: each opens what it stands for, by
/// pointer or keyboard, with its own name for VoiceOver.
fn room_things(ui: &mut egui::Ui, app: &mut App, i: usize, r: &Resident, rect: Rect) {
    let sp = house::spots(r, rect.width(), rect.height());
    let id = app.agents[i].id;
    let n = r.life.shelf;
    let things = [
        (sp.shelf, "shelf", if n == 1 { "Shelf: 1 finished job. Open it on Work".to_string() } else { format!("Shelf: {n} finished jobs. Open them on Work") }),
        (sp.tray, "tray", "The latest result. Open it".to_string()),
        (sp.window, "window", "The window onto its browser. Show the browser".to_string()),
    ];
    for (spot, key, name) in things {
        let Some(s) = spot else { continue };
        let at = s.translate(rect.min.to_vec2());
        let resp = ui.interact(at, egui::Id::new(("room-thing", key, id)), Sense::click());
        crate::widgets::named(ui, &resp, egui::WidgetType::Button, &name, None);
        crate::work::spot_pub(format!("room-{key}"), at);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(at.expand(3.0), 6.0, egui::Stroke::new(2.0_f32, Color32::WHITE));
        }
        let resp = resp.on_hover_text(&name);
        if resp.clicked() {
            open_thing(app, key, id);
        }
    }
}

/// The 3D room's shelf, tray and window: each opens what it stands for, by
/// pointer or keyboard, with the same names as the flat room's.
fn alive_things(ui: &mut egui::Ui, app: &mut App, i: usize, out: &crate::alive::Out) {
    let id = app.agents[i].id;
    for (key, at) in &out.things {
        let name = match *key {
            "shelf" => {
                let n = resident_of(app, i, &app.needs()).life.shelf;
                if n == 1 { "Shelf: 1 finished job. Open it on Work".to_string() } else { format!("Shelf: {n} finished jobs. Open them on Work") }
            }
            "tray" => "The latest result. Open it".to_string(),
            _ => "The window onto its browser. Show the browser".to_string(),
        };
        let resp = ui.interact(*at, egui::Id::new(("room-thing", *key, id)), Sense::click());
        crate::widgets::named(ui, &resp, egui::WidgetType::Button, &name, None);
        crate::work::spot_pub(format!("room-{key}"), *at);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            ui.painter().rect_stroke(*at, 8.0, egui::Stroke::new(2.0_f32, Color32::from_white_alpha(170)));
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(at.expand(3.0), 6.0, egui::Stroke::new(2.0_f32, Color32::WHITE));
        }
        let resp = resp.on_hover_text(&name);
        if resp.clicked() {
            open_thing(app, key, id);
        }
    }
}

/// What a thing in the room opens.
pub fn open_thing(app: &mut App, key: &str, id: u64) {
    match key {
        "shelf" => {
            app.tab = Tab_::Tasks;
            app.house.filter = Some(id);
        }
        "tray" => {
            if let Some((room, mid)) = latest_result(app, id) {
                match room {
                    Some(rid) => {
                        if let Some(ci) = app.channels.iter().position(|c| c.id == rid) {
                            app.selected_channel = ci;
                            app.tab = Tab_::Channels;
                            app.board_ui.jump_to = Some(mid);
                        }
                    }
                    None => {
                        if let Some(i) = app.agents.iter().position(|a| a.id == id) {
                            app.show_chat_message(i, mid);
                        }
                    }
                }
            }
        }
        _ => app.show_browser_window(id),
    }
}

/// One agent as the house draws it.
pub fn resident_of(app: &App, i: usize, needs: &[crate::work::Need]) -> Resident {
    let a = &app.agents[i];
    Resident {
        name: a.name.clone(),
        kind: Kind::of(a.seed),
        plum: birds::plumage(a.palette),
        seed: a.seed,
        palette: a.palette,
        place: place_of(app, i),
        act: act_of(app, i, needs),
        done: progress(app, i),
        id: (a.id % 97) as f32 * 0.37,
        paused: a.session == SessionState::Paused,
        life: life_of(app, i),
    }
}

// ------------------------------------------------------------ rooms

/// The members of a room as the house draws them, and who is answering.
fn room_seats(app: &App, ci: usize) -> Vec<(Resident, bool)> {
    let needs = app.needs();
    let ch = &app.channels[ci];
    let speaking: Vec<u64> = app.room_jobs.values().filter(|(c, _)| *c == ch.id).map(|(_, a)| *a).collect();
    ch.members
        .iter()
        .filter_map(|m| app.agents.iter().position(|a| a.id == *m))
        .map(|i| {
            let a = &app.agents[i];
            let r = Resident {
                name: a.name.clone(),
                kind: Kind::of(a.seed),
                plum: birds::plumage(a.palette),
                seed: a.seed,
                palette: a.palette,
                place: place_of(app, i),
                act: {
                    // at the table by day, a resting member is awake and listening
                    let act = act_of(app, i, &needs);
                    if act == Act::Rest && a.session != SessionState::Paused && app.house.eve < 0.5 { Act::Idle } else { act }
                },
                done: None,
                id: (a.id % 97) as f32 * 0.37,
                paused: a.session == SessionState::Paused,
                life: life_of(app, i),
            };
            (r, speaking.contains(&a.id))
        })
        .collect()
}

/// A room: everyone at one table, the one answering standing up, and the
/// room's board on the wall above (its files, when those are open).
fn room_scene(ui: &mut egui::Ui, app: &mut App) {
    step(ui, app);
    let ci = app.selected_channel.min(app.channels.len().saturating_sub(1));
    let all = room_seats(app, ci);
    let shown = all.len().min(9);
    let seats: Vec<house::Seat> = all.iter().take(shown).map(|(r, s)| house::Seat { r, speaking: *s }).collect();
    let rect = ui.max_rect();
    let (_, resp) = ui.allocate_exact_size(rect.size(), Sense::hover());
    let who: Vec<String> = all.iter().map(|(r, s)| format!("{}{}", r.name, if *s { " (answering)" } else { "" })).collect();
    let words = format!("The room {} with one table. Around it: {}.", app.channels[ci].name, if who.is_empty() { "nobody yet".to_string() } else { who.join(", ") });
    crate::widgets::named(ui, &resp, egui::WidgetType::Label, &words, None);
    let mut c = Canvas::new();
    let t = scene_time(ui, app);
    let lively = all.iter().any(|(r, s)| *s || r.act == Act::Ask);
    let mut live = false;
    if crate::alive::usable() && !seats.is_empty() {
        // the birds at the table are the live 3D birds: they blink, talk,
        // listen and turn to whoever is answering
        live = true;
        house::group_part(&mut c, rect, &seats, all.len() - shown, t, app.house.eve, house::Part::Wall);
        paint(&ui.painter_at(rect), c);
        let members: Vec<usize> = app.channels[ci].members.iter().filter_map(|m| app.agents.iter().position(|a| a.id == *m)).take(shown).collect();
        let who: Vec<crate::alive::Who> = members
            .iter()
            .zip(seats.iter())
            .map(|(&i, seat)| {
                let a = &app.agents[i];
                let look = crate::alive::look_of(a.seed, a.palette, a.outfit.as_deref(), seat.r.place, &a.role);
                let pose = if seat.r.act == Act::Ask {
                    crate::alive::bird::Pose::Ask
                } else if seat.speaking {
                    crate::alive::bird::Pose::Talk
                } else if seat.r.act == Act::Rest {
                    crate::alive::bird::Pose::Sleep
                } else if seat.r.act == Act::Think {
                    crate::alive::bird::Pose::Think
                } else {
                    // listening, a cup in hand
                    crate::alive::bird::Pose::Tea
                };
                // writing blind: head down over its own page, back to the table
                let blind = app.writing_blind(a.id);
                let pose = if blind { crate::alive::bird::Pose::Work } else { pose };
                crate::alive::Who { id: a.id, look, pose, room: 0, name: a.name.clone(), away: false, shelf: 0, tray: false, web: false, blind }
            })
            .collect();
        let br = house::group_birds_rect(rect, seats.len());
        let rooms = [crate::alive::world::RoomSpec { place: 0, rug: 0xffffff, lived: false }];
        let out = show_alive(ui, app, br, &rooms, &who, crate::alive::Shot::Table, t);
        let xs: Vec<f32> = out.birds.iter().map(|b| b.center().x - rect.min.x).collect();
        let mut front = Canvas::new();
        house::group_part(&mut front, rect, &seats, all.len() - shown, t, app.house.eve, house::Part::Front(&xs));
        // above each head: the asker's call, the speaker's bubble
        for (k, seat) in seats.iter().enumerate() {
            let Some(b) = out.birds.get(k) else { continue };
            let (x, top) = (b.center().x, b.top() + b.height() * 0.08);
            if seat.r.act == Act::Ask {
                birds::call_for(&mut front, x, top - 6.0, t, seat.r.life.stuck);
            } else if seat.speaking {
                front.save();
                front.translate(x + b.width() * 0.32, top - 4.0);
                front.bx(-24.0, -24.0, 48.0, 30.0, 12.0, Color32::WHITE);
                front.poly(&[(-6.0, 5.0), (6.0, 5.0), (-8.0, 14.0)], Color32::WHITE);
                for q in 0..3 {
                    front.ell(-11.0 + q as f32 * 11.0, -9.0 + (t * 6.0 + q as f32).sin() * 2.5, 3.4, 3.4, crate::canvas::hx(0x14302e));
                }
                front.restore();
            }
        }
        paint(&ui.painter_at(rect), front);
    } else {
        let _ = house::group(&mut c, rect, &seats, all.len() - shown, t, app.house.eve);
        paint(&ui.painter_at(rect), c);
    }
    // closed, the board is a small cork board on the wall and the files a
    // stack of paper on the table: click either (or Tab to it) to open it
    if !app.house.room_list && !app.board_open && !app.files_open {
        place_things(ui, app, ci, rect);
    }
    // the board hangs on the wall
    if !app.house.room_list && (app.board_open || app.files_open) {
        let eve = app.house.eve > 0.5;
        let br = Rect::from_min_max(egui::pos2(rect.left() + rect.width() * 0.04, rect.top() + rect.height() * 0.05), egui::pos2(rect.right() - rect.width() * 0.04, rect.top() + rect.height() * 0.48));
        let wood = if eve { crate::canvas::hx(0x5d3832) } else { crate::canvas::hx(0x8f5a35) };
        let cork = if eve { crate::canvas::hx(0xa8714a) } else { crate::canvas::hx(0xc98d58) };
        ui.painter().rect_filled(br, egui::Rounding::same(6.0), wood);
        let inner = br.shrink(10.0);
        ui.painter().rect_filled(inner, egui::Rounding::same(3.0), cork);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner.shrink2(Vec2::new(14.0, 10.0))));
        child.set_clip_rect(inner);
        if app.files_open {
            crate::roomfiles::panel(&mut child, app, ci);
        } else {
            crate::board::panel(&mut child, app, ci);
        }
    }
    if live {
        // live birds blink and breathe: a few frames a second even when quiet
        pace_alive(ui, app, lively);
    } else {
        pace(ui, app, lively);
    }
}

/// The room's board on the wall and its files on the table, closed.
fn place_things(ui: &mut egui::Ui, app: &mut App, ci: usize, rect: Rect) {
    let eve = app.house.eve > 0.5;
    let (w, h) = (rect.width(), rect.height());
    let notes = app.channels[ci].board.len();
    let files = app.room_file_count(ci);
    // the board: wood frame, cork, a few paper notes (as many as there are, up to six)
    let bw = (w * 0.30).clamp(120.0, 260.0);
    let br = Rect::from_min_size(egui::pos2(rect.center().x - bw / 2.0, rect.top() + h * 0.07), Vec2::new(bw, bw * 0.58));
    let resp = ui.interact(br, ui.id().with(("wall_board", ci)), Sense::click());
    let p = ui.painter();
    let wood = if eve { crate::canvas::hx(0x5d3832) } else { crate::canvas::hx(0x8f5a35) };
    let cork = if eve { crate::canvas::hx(0xa8714a) } else { crate::canvas::hx(0xc98d58) };
    p.rect_filled(br, egui::Rounding::same(6.0), wood);
    let inner = br.shrink(8.0);
    p.rect_filled(inner, egui::Rounding::same(3.0), cork);
    const PAPER: [u32; 5] = [0xf6d77a, 0xf4b6c2, 0xb7e1c1, 0xb9d4f1, 0xf7c59f];
    let shown = notes.min(6);
    let nw = (inner.width() - 16.0) / 3.0 - 6.0;
    for k in 0..shown {
        let (cx, cy) = ((k % 3) as f32, (k / 3) as f32);
        let r = Rect::from_min_size(egui::pos2(inner.left() + 8.0 + cx * (nw + 6.0), inner.top() + 8.0 + cy * (inner.height() / 2.0 - 4.0)), Vec2::new(nw, inner.height() / 2.0 - 12.0));
        p.rect_filled(r, egui::Rounding::same(2.0), crate::canvas::hx(PAPER[k % 5]));
    }
    if resp.hovered() || resp.has_focus() {
        p.rect_stroke(br.expand(3.0), 8.0, egui::Stroke::new(2.5_f32, AMBER()));
    }
    let board_words = if notes == 0 { "The board, empty. Open it".to_string() } else { format!("The board, {notes} notes. Open it") };
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, &board_words, None);
    if resp.on_hover_text(board_words).clicked() {
        app.board_open = true;
        app.files_open = false;
    }
    // the files: a stack of paper at the end of the table
    let fr = Rect::from_min_size(egui::pos2(rect.left() + w * 0.86 - 26.0, rect.top() + h * 0.80 - 30.0), Vec2::new(52.0, 30.0));
    let resp = ui.interact(fr, ui.id().with(("table_files", ci)), Sense::click());
    let p = ui.painter();
    let sheets = files.clamp(1, 4);
    for k in 0..sheets {
        let y = fr.bottom() - 6.0 - k as f32 * 5.0;
        let r = Rect::from_min_max(egui::pos2(fr.left() + (k % 2) as f32 * 3.0, y - 5.0), egui::pos2(fr.right() - ((k + 1) % 2) as f32 * 3.0, y));
        p.rect_filled(r, egui::Rounding::same(1.5), if files == 0 { crate::canvas::hx(0xe9e2d2) } else { crate::canvas::hx(0xfffaf0) });
        p.rect_stroke(r, egui::Rounding::same(1.5), egui::Stroke::new(1.0_f32, crate::canvas::hx(0xbfae94)));
    }
    if resp.hovered() || resp.has_focus() {
        p.rect_stroke(fr.expand(4.0), 6.0, egui::Stroke::new(2.5_f32, AMBER()));
    }
    let file_words = if files == 0 { "Files on the table: none shared yet. Open them".to_string() } else { format!("Files on the table, {files}. Open them") };
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, &file_words, None);
    if resp.on_hover_text(file_words).clicked() {
        app.files_open = true;
    }
}

/// Rooms: the list of rooms, and a way to start a new one.
fn rooms_text(ui: &mut egui::Ui, app: &mut App) {
    ui.label(RichText::new("Rooms").color(CREAM()).size(ts(30.0)).family(crate::theme::strong_family()));
    ui.label(RichText::new("Several agents at one table, answering in turn.").color(FOG()).size(ts(17.0)));
    ui.add_space(10.0);
    let foot = 44.0 + 20.0;
    egui::ScrollArea::vertical().drag_to_scroll(false).id_salt("rooms_rows").auto_shrink([false, false]).max_height(ui.available_height() - foot).show(ui, |ui| {
        crate::widgets::follow_focus(ui);
        for i in 0..app.channels.len() {
            room_row(ui, app, i);
        }
    });
    ui.add_space(10.0);
    if button(ui, "New room", true).clicked() && app.room_form.is_none() {
        app.open_new_room();
    }
}

fn room_row(ui: &mut egui::Ui, app: &mut App, i: usize) {
    let (name, topic, archived, unread, members) = {
        let c = &app.channels[i];
        (c.name.clone(), c.topic.clone(), c.archived, c.unread, c.members.clone())
    };
    let w = ui.available_width();
    let h = ts(16.0) + ts(15.0) * 1.4 + 48.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let on = app.selected_channel == i;
    if on || resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, egui::Rounding::same(10.0), BG_CARD_HI());
    }
    let p = ui.painter();
    let x = r.min.x + 10.0;
    let ng = p.layout_no_wrap(name.clone(), egui::FontId::new(ts(16.0), crate::theme::strong_family()), if archived { FOG() } else { CREAM() });
    p.galley(egui::pos2(x, r.min.y + 8.0), ng.clone(), CREAM());
    // one line of topic, ending in an ellipsis clear of the unread count
    let topic_w = w - 20.0 - if unread > 0 { 40.0 } else { 0.0 };
    let mut job = egui::text::LayoutJob::simple_singleline(topic.clone(), egui::FontId::proportional(ts(15.0)), FOG());
    job.wrap = egui::text::TextWrapping { max_width: topic_w, max_rows: 1, break_anywhere: false, overflow_character: Some('\u{2026}') };
    let tg = p.layout_job(job);
    p.galley(egui::pos2(x, r.min.y + 8.0 + ng.size().y), tg, FOG());
    let mut fx = x;
    let fy = r.max.y - 18.0;
    for m in members.iter().take(8) {
        if let Some(a) = app.agent_by_id(*m) {
            face(ui, Rect::from_center_size(egui::pos2(fx + 13.0, fy), Vec2::splat(26.0)), a.seed, a.palette, false);
            fx += 22.0;
        }
    }
    if unread > 0 {
        let c = egui::pos2(r.max.x - 22.0, r.center().y);
        p.circle_filled(c, 11.0, AMBER());
        p.text(c, egui::Align2::CENTER_CENTER, if unread > 9 { "9+".into() } else { unread.to_string() }, egui::FontId::new(ts(13.0), crate::theme::strong_family()), crate::theme::on_accent());
    }
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, &format!("Room {name}{}. Open", if unread > 0 { format!(", {unread} unread") } else { String::new() }), Some(on));
    if resp.hovered() && !resp.clicked() && app.selected_channel != i {
        // hovering shows the room's table on the right
    }
    if resp.clicked() {
        app.selected_channel = i;
        app.channels[i].unread = 0;
        app.house.room_list = false;
    }
    resp.context_menu(|ui| {
        ui.set_min_width(180.0);
        if ui.button("Edit room...").clicked() {
            app.selected_channel = i;
            app.open_edit_room(i);
            ui.close_menu();
        }
        if ui.add_enabled(app.channels[i].unread > 0, egui::Button::new("Mark as read")).clicked() {
            app.channels[i].unread = 0;
            ui.close_menu();
        }
        ui.separator();
        if ui.button(if archived { "Restore room" } else { "Archive room" }).clicked() {
            app.channels[i].archived = !archived;
            app.say(if archived { "Room restored with its history" } else { "Room archived; history kept" });
            ui.close_menu();
        }
    });
    ui.add_space(4.0);
}

/// Inside a room: a way back to the list, then its chat.
fn room_text(ui: &mut egui::Ui, app: &mut App) {
    if crate::icons::glyph_button(ui, crate::icons::Icon::Back, "All rooms", crate::theme::accent_bright(), egui::Color32::TRANSPARENT, true).clicked() {
        app.house.room_list = true;
        return;
    }
    crate::channels::room_body(ui, app);
}

// ------------------------------------------------------------ the menu

/// Which menu item a page belongs under.
fn section(app: &App) -> u8 {
    match app.tab {
        Tab_::Agents => 0,
        Tab_::Channels => 1,
        Tab_::Tasks | Tab_::Schedule | Tab_::Workflows | Tab_::Usage => 2,
        Tab_::Library | Tab_::Browser => 3,
        Tab_::Settings => 4,
        Tab_::Projects => 5,
    }
}

/// The menu: Home, Rooms, Work, Library, then Search and Settings.
pub fn nav(ui: &mut egui::Ui, app: &mut App) {
    let cur = section(app);
    // the words and the two icons share the panel's width: the space around
    // each word gives way first, then the icons' padding, so nothing collides
    // (with very large text the words themselves step down, never under 14 pt)
    let words = ["Home", "Rooms", "Projects", "Work", "Library"];
    let many = words.len() as f32;
    let room = ui.available_width() + 20.0 - many * 2.0;
    let icon_full = 40.0_f32.max(ts(16.0) * 2.2);
    let measure = |size: f32| -> f32 {
        let f = egui::FontId::new(size, crate::theme::strong_family());
        words.iter().map(|w| ui.painter().layout_no_wrap(w.to_string(), f.clone(), FOG()).size().x).sum()
    };
    let natural = measure(ts(16.0));
    let least = many * 8.0 + 2.0 * (ts(20.0) + 8.0);
    let size = if natural + least <= room { ts(16.0) } else { (ts(16.0) * (room - least) / natural).max(14.0) };
    let font = egui::FontId::new(size, crate::theme::strong_family());
    let words_w = measure(size);
    let pad = ((room - words_w - 2.0 * icon_full) / many).clamp(8.0, 22.0);
    let icon = (room - words_w - many * pad).div_euclid(2.0).clamp(ts(20.0) + 8.0, icon_full);
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("nav_icon"), icon));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.add_space(-10.0);
        for (n, word) in [(0u8, "Home"), (1, "Rooms"), (5, "Projects"), (2, "Work"), (3, "Library")] {
            // on an agent's page Home isn't where you are: no underline
            let on = cur == n && !(n == 0 && app.house.in_agent);
            let g = ui.painter().layout_no_wrap(word.to_string(), font.clone(), if on { CREAM() } else { FOG() });
            let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + pad, 40.0_f32.max(ts(16.0) * 2.2)), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, egui::Rounding::same(8.0), BG_CARD_HI());
            }
            let col = if on { CREAM() } else { FOG() };
            ui.painter().galley(egui::pos2(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, col);
            if on {
                ui.painter().rect_filled(Rect::from_min_max(egui::pos2(r.min.x, r.max.y - 3.0), r.max), 0.0, AMBER());
            }
            let badge = match n {
                2 => app.needs_count(),
                5 => app.projects.needs(),
                _ => 0,
            };
            if badge > 0 {
                let c = egui::pos2(r.max.x - 6.0, r.min.y + 9.0);
                ui.painter().circle_filled(c, 4.5, EMBER());
            }
            let label = if badge > 0 { format!("{word}, {badge} need you") } else { word.to_string() };
            crate::widgets::named(ui, &resp, egui::WidgetType::SelectableLabel, &label, Some(on));
            if resp.clicked() {
                match n {
                    0 => {
                        app.tab = Tab_::Agents;
                        app.house.in_agent = false;
                    }
                    1 => {
                        app.tab = Tab_::Channels;
                        app.house.room_list = true;
                    }
                    2 => app.tab = Tab_::Tasks,
                    5 => crate::projects_ui::street_view(app),
                    _ => app.tab = Tab_::Library,
                }
                app.house.about = false;
            }
            let _ = on;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(-10.0);
            let s = icon_btn(ui, crate::icons::Icon::Sliders, "Settings", cur == 4);
            if s.clicked() {
                app.tab = Tab_::Settings;
            }
            let f = icon_btn(ui, crate::icons::Icon::Search, "Search (Cmd K)", false);
            if f.clicked() {
                app.palette_open = true;
            }
            // the empty stretch of the menu is where a short notice shows
            let free = ui.available_rect_before_wrap();
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(TOAST_SLOT), free.shrink2(Vec2::new(8.0, 0.0))));
        });
    });
}

/// Where the short notice ("Session resumed") may show this frame: the
/// menu's empty stretch, or the sky of the scene beside the text.
pub const TOAST_SLOT: &str = "toast_slot";

fn icon_btn(ui: &mut egui::Ui, icon: crate::icons::Icon, label: &str, on: bool) -> egui::Response {
    let full = 40.0_f32.max(ts(16.0) * 2.2);
    let w = ui.ctx().data(|d| d.get_temp::<f32>(egui::Id::new("nav_icon"))).unwrap_or(full).min(full);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, full), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, egui::Rounding::same(8.0), BG_CARD_HI());
    }
    crate::icons::draw(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(ts(20.0))), icon, if on { CREAM() } else { FOG() }, 1.0);
    if on {
        ui.painter().rect_filled(Rect::from_min_max(egui::pos2(r.min.x, r.max.y - 3.0), r.max), 0.0, AMBER());
    }
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, label, Some(on));
    resp.on_hover_text(label)
}

// ------------------------------------------------------------ buttons

/// The house's buttons: 44 high, rounded 10, semibold. `go` is the one main
/// action (filled); the rest are soft.
pub fn button(ui: &mut egui::Ui, text: &str, go: bool) -> egui::Response {
    let (fill, ink) = if go { (AMBER(), crate::theme::on_accent()) } else { (BG_CARD_HI(), CREAM()) };
    pill(ui, text, fill, ink)
}

pub fn pill(ui: &mut egui::Ui, text: &str, fill: Color32, ink: Color32) -> egui::Response {
    pill_padded(ui, text, fill, ink, 36.0)
}

/// A pill with `pad` points of room around its words (side to side).
pub fn pill_padded(ui: &mut egui::Ui, text: &str, fill: Color32, ink: Color32, pad: f32) -> egui::Response {
    let font = egui::FontId::new(ts(15.5), crate::theme::strong_family());
    let g = ui.painter().layout_no_wrap(text.to_string(), font, ink);
    let size = Vec2::new(g.size().x + pad, 44.0_f32.max(g.size().y + 16.0));
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.hovered() { crate::theme::mix(fill, ink, 0.08) } else { fill };
    ui.painter().rect_filled(r, egui::Rounding::same(10.0), fill);
    ui.painter().galley(egui::pos2(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, ink);
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, text, None);
    resp
}

// ------------------------------------------------------------ Home's text

fn greeting(eve: bool) -> &'static str {
    // the words follow the look: an evening house says good evening
    if eve {
        return "Good evening";
    }
    match crate::theme::local_hour() {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

/// The person's first name, from "About me" if it starts with one.
fn first_name(app: &App) -> Option<String> {
    let s = app.about_me.trim();
    let rest = s.strip_prefix("I'm ").or_else(|| s.strip_prefix("I am ")).or_else(|| s.strip_prefix("My name is "))?;
    let w: String = rest.chars().take_while(|c| c.is_alphabetic() || *c == '-').collect();
    (!w.is_empty()).then_some(w)
}

/// One orange card: who needs the person, what for, and the answer buttons.
pub fn ask_card(ui: &mut egui::Ui, app: &mut App, n: &crate::work::Need) {
    let fill = crate::theme::ask_fill();
    let ink = crate::theme::ask_ink();
    let w = ui.available_width() - 26.0;
    let agent_id = app.agents[n.agent].id;
    let card = egui::Frame::none().fill(fill).rounding(14.0).inner_margin(13.0).show(ui, |ui| {
        ui.set_width(w);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
            let a = &app.agents[n.agent];
            face(ui, r, a.seed, a.palette, false);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                let title = if n.kind == crate::work::NeedKind::Stuck { format!("{} is going in circles", a.name) } else { format!("{} needs you", a.name) };
                ui.label(RichText::new(title).color(ink).size(ts(16.0)).family(crate::theme::strong_family()));
                // the question in at most three lines; the rest is a click away
                let mut job = egui::text::LayoutJob::simple(n.text.clone(), egui::FontId::proportional(ts(15.0)), ink, ui.available_width());
                job.wrap.max_rows = 3;
                job.wrap.overflow_character = Some('\u{2026}');
                let g = ui.painter().layout_job(job);
                let (qr, qresp) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(qr.min, g, ink);
                crate::widgets::name_text(ui, &qresp, &n.text);
            });
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            if n.kind == crate::work::NeedKind::Approval {
                if pill(ui, "Allow once", ink, Color32::WHITE).clicked() {
                    app.answer_approval(n.agent, n.msg, true);
                    VISIT_ANSWER.with(|a| a.set(Some((agent_id, true))));
                }
                if pill(ui, "Don\u{2019}t allow", crate::canvas::hx(0xffd9bf), ink).clicked() {
                    app.answer_approval(n.agent, n.msg, false);
                    VISIT_ANSWER.with(|a| a.set(Some((agent_id, false))));
                }
                if pill(ui, "Open", crate::canvas::hx(0xffd9bf), ink).clicked() {
                    step_in(app, n.agent);
                }
            } else if pill(ui, "Open", ink, Color32::WHITE).clicked() {
                step_in(app, n.agent);
            }
        });
    });
    // where the card is, for the bird that comes to stand on it
    let t = ui.input(|i| i.time);
    VISIT_CARD.with(|c| c.set(Some((card.response.rect, t))));
}

/// Home's text: hello, who needs you, what everyone is on, and the two ways
/// to start something.
fn home_text(ui: &mut egui::Ui, app: &mut App) {
    if app.agents.is_empty() {
        egui::ScrollArea::vertical().drag_to_scroll(false).auto_shrink([false, false]).show(ui, |ui| crate::shell::first_run(ui, app));
        return;
    }
    let needs = app.needs();
    let (rs, idx) = residents(app);
    let busy = rs.iter().filter(|r| matches!(r.act, Act::Work | Act::Think | Act::Talk)).count();
    let hello = match first_name(app) {
        Some(n) => format!("{}, {n}", greeting(app.house.eve > 0.5)),
        None => greeting(app.house.eve > 0.5).to_string(),
    };
    let need_words = match needs.len() {
        0 => "nobody needs you".to_string(),
        1 => "1 needs you".to_string(),
        n => format!("{n} need you"),
    };
    // a bird comes to stand on the card below: its corner stays clear of
    // the words, which wrap rather than run under it
    let words_w = if needs.is_empty() { ui.available_width() } else { (ui.available_width() - VISIT_W * 0.5 - ON_CARD * 0.6).max(160.0) };
    ui.scope(|ui| {
        ui.set_max_width(words_w);
        ui.add(egui::Label::new(RichText::new(hello).color(CREAM()).size(ts(30.0)).family(crate::theme::strong_family())).wrap());
        ui.add(egui::Label::new(RichText::new(format!("{busy} working, {need_words}.")).color(FOG()).size(ts(17.0))).wrap());
    });
    ui.add_space(10.0);
    // the three buttons at the foot share one row, their padding giving
    // way first; only when even that won't do (very large text) do they
    // take two rows, and the list above leaves them exactly that room
    let (foot, foot_pad) = {
        let f = egui::FontId::new(ts(15.5), crate::theme::strong_family());
        let pill_h = 44.0_f32.max(ui.painter().layout_no_wrap("Ag".into(), f.clone(), CREAM()).size().y + 16.0);
        let mut labels = vec!["New agent", "Night shift", "Just watch"];
        if app.calm {
            labels.push(CALM_PILL);
        }
        let words: Vec<f32> = labels.iter().map(|t| ui.painter().layout_no_wrap(t.to_string(), f.clone(), CREAM()).size().x).collect();
        let avail = ui.available_width();
        let pad = ((avail - words.iter().sum::<f32>() - 16.0) / 3.0).clamp(18.0, 36.0);
        let (mut rows, mut x) = (1.0, 0.0);
        for w in words.iter().map(|w| w + pad) {
            if x > 0.0 && x + 8.0 + w > avail {
                rows += 1.0;
                x = w;
            } else {
                x += if x > 0.0 { 8.0 } else { 0.0 } + w;
            }
        }
        (rows * pill_h + (rows - 1.0) * 8.0 + 20.0, pad)
    };
    let out = egui::ScrollArea::vertical().drag_to_scroll(false).id_salt("home_rows").auto_shrink([false, false]).max_height(ui.available_height() - foot).show(ui, |ui| {
        crate::widgets::follow_focus(ui);
        // one question at a time, in full; the rest wait on Work, so the
        // list of agents always has room under it
        if let Some(n) = needs.first() {
            ask_card(ui, app, n);
            ui.add_space(6.0);
        }
        if needs.len() > 1 {
            let more = needs.len() - 1;
            let r = crate::widgets::link(ui, &format!("{more} more need{} you, on Work \u{2192}", if more == 1 { "s" } else { "" }));
            if r.clicked() {
                app.tab = Tab_::Tasks;
                app.work.mine_only = true;
            }
            ui.add_space(8.0);
        } else {
            ui.add_space(4.0);
        }
        // pages pinned to the house: one quiet line each, above the agents
        if app.pages.iter().any(|p| p.pins.contains(&crate::pages::Pin::House)) {
            crate::pages_ui::pinned(ui, app, crate::pages::Pin::House);
            ui.add_space(6.0);
        }
        for (k, &i) in idx.iter().enumerate() {
            if rs[k].act == Act::Ask && needs.first().is_some_and(|n| n.agent == i) {
                continue;
            }
            agent_row(ui, app, i, rs[k].act);
        }
        let archived = app.archived_agents();
        if !archived.is_empty() {
            ui.add_space(8.0);
            let open_id = egui::Id::new("home_archived_open");
            let open = ui.ctx().data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
            if crate::widgets::quiet(ui, &format!("Archived \u{00b7} {}", archived.len())).clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(open_id, !open));
            }
            if open {
                for i in archived {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&app.agents[i].name).color(FOG()).size(ts(15.0)));
                        if crate::widgets::quiet(ui, "restore").clicked() {
                            crate::shell::run_agent_action(app, i, crate::shell::AgentAction::Archive);
                        }
                    });
                }
            }
        }
    });
    // more below: the list's foot fades into the panel, so it reads as one
    // that scrolls rather than a card cut in half
    let view = out.inner_rect;
    if out.state.offset.y + view.height() < out.content_size.y - 1.0 {
        // one soft gradient, see-through at the top and the panel's colour at the foot
        let band = Rect::from_min_max(egui::pos2(view.left(), view.bottom() - 36.0), view.max);
        let mut mesh = egui::Mesh::default();
        let (clear, solid) = (crate::theme::tinted(BG_PANEL(), 0), BG_PANEL());
        for (pos, col) in [(band.left_top(), clear), (band.right_top(), clear), (band.right_bottom(), solid), (band.left_bottom(), solid)] {
            mesh.colored_vertex(pos, col);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter_at(view).add(egui::Shape::mesh(mesh));
    }
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        if pill_padded(ui, "New agent", AMBER(), crate::theme::on_accent(), foot_pad).on_hover_text("Cmd N").clicked() {
            crate::creator::open_draft(app);
        }
        if pill_padded(ui, "Night shift", BG_CARD_HI(), CREAM(), foot_pad).clicked() {
            open_night_shift(app);
        }
        if pill_padded(ui, "Just watch", BG_CARD_HI(), CREAM(), foot_pad).on_hover_text("Hide the panels and watch the house. Esc brings them back.").clicked() {
            app.house.watch = true;
        }
        // Calm holds the birds still: say so where they are, and undo it in one click
        if app.calm && pill_padded(ui, CALM_PILL, BG_PANEL(), FOG(), foot_pad).on_hover_text("Calm motion is on: the birds hold their poses. Click to let them move.").clicked() {
            app.calm = false;
            app.say("Calm motion off");
        }
    });
}

/// The quiet control on Home while Calm motion is on.
const CALM_PILL: &str = "Calm is on \u{00b7} let them move";

/// The night shift: the room with one running, else the first room.
fn open_night_shift(app: &mut App) {
    let ci = app.shifts.iter().find(|s| s.live()).and_then(|s| app.channels.iter().position(|c| c.id == s.room)).or(if app.channels.is_empty() { None } else { Some(0) });
    match ci {
        Some(ci) => crate::nightshift_ui::open(app, ci),
        None => app.note_for_you("A night shift runs in a room. Make a room first (Rooms), then start one there."),
    }
}

/// One agent in Home's list: face, name, what it's on. Click to step in.
fn agent_row(ui: &mut egui::Ui, app: &mut App, i: usize, act: Act) {
    let (name, job, seed, pal, unread) = {
        let a = &app.agents[i];
        (a.name.clone(), job_line(app, i), a.seed, a.palette, a.unread)
    };
    let w = ui.available_width();
    let h = 46.0_f32.max(ts(16.0) + ts(15.0) * 1.4 + 12.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h + 12.0), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, egui::Rounding::same(10.0), BG_CARD_HI());
    }
    let fr = Rect::from_min_size(egui::pos2(r.min.x + 8.0, r.center().y - 23.0), Vec2::splat(46.0));
    face(ui, fr, seed, pal, app.agents[i].session == SessionState::Paused);
    let x = fr.max.x + 13.0;
    let p = ui.painter();
    let ng = p.layout_no_wrap(name.clone(), egui::FontId::new(ts(16.0), crate::theme::strong_family()), CREAM());
    let room = r.max.x - x - if unread > 0 { 40.0 } else { 8.0 };
    let jg = p.layout(job.clone(), egui::FontId::proportional(ts(15.0)), FOG(), room);
    let top = r.center().y - (ng.size().y + jg.size().y.min(ts(15.0) * 2.8)) / 2.0;
    p.galley(egui::pos2(x, top), ng.clone(), CREAM());
    let clip = Rect::from_min_size(egui::pos2(x, top + ng.size().y), Vec2::new(room, ts(15.0) * 2.8));
    ui.painter_at(clip).galley(clip.min, jg, FOG());
    if unread > 0 {
        let c = egui::pos2(r.max.x - 22.0, r.center().y);
        let txt = if unread > 9 { "9+".to_string() } else { unread.to_string() };
        let g = p.layout_no_wrap(txt, egui::FontId::new(ts(13.0), crate::theme::strong_family()), crate::theme::on_accent());
        let pr = Rect::from_center_size(c, Vec2::new((g.size().x + 12.0).max(22.0), 22.0));
        p.rect_filled(pr, egui::Rounding::same(11.0), AMBER());
        p.galley(egui::pos2(c.x - g.size().x / 2.0, c.y - g.size().y / 2.0), g, crate::theme::on_accent());
    }
    let label = format!("{name}, {}. {job}{}", act_words(act), if unread > 0 { format!(", {unread} unread") } else { String::new() });
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, &label, None);
    if resp.clicked() {
        step_in(app, i);
    }
    resp.context_menu(|ui| {
        if let Some(act) = crate::shell::agent_menu(ui, &app.agents[i]) {
            crate::shell::run_agent_action(app, i, act);
            ui.close_menu();
        }
    });
}

// ------------------------------------------------------------ the frame

/// How wide the text panel is for this page.
pub(crate) fn panel_width(app: &App, screen: f32) -> f32 {
    match crate::workside::layout(app, screen) {
        crate::workside::Layout::Split(w, _) => return w,
        crate::workside::Layout::One(_) => return screen,
        crate::workside::Layout::Bird => {}
    }
    if (app.tab == Tab_::Agents && app.house.in_agent) || (app.tab == Tab_::Channels && !app.house.room_list) {
        700.0_f32.min(screen * 0.54).max(360.0)
    } else if screen < 1000.0 {
        372.0
    } else {
        400.0
    }
}

/// Pages beside the scene: Home and an agent's room. Everything else is a
/// page under the menu.
fn beside_scene(app: &App) -> bool {
    !app.onboarded || app.draft.open || app.shift_setup.open || (app.tab == Tab_::Agents && !app.agents.is_empty()) || (app.tab == Tab_::Channels && !app.channels.is_empty())
}

/// The whole window, every frame.
pub fn frame(ctx: &egui::Context, app: &mut App) {
    crate::workside::settle(ctx, app);
    if app.house.in_agent && app.selected >= app.agents.len() {
        app.house.in_agent = false;
    }
    if app.house.watch && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.house.watch = false;
    } else if app.house.in_agent && app.tab == Tab_::Agents && ctx.input(|i| i.key_pressed(egui::Key::Escape)) && ctx.memory(|m| m.focused().is_none() && !m.any_popup_open()) && !app.house.about {
        // Esc on an agent's page, with nothing typed in or open: close the
        // work beside the chat, then back to the house
        if !crate::workside::esc(app, ctx.screen_rect().width()) {
            back_to_house(app);
        }
    }
    // the click that brings the window to the front opens no room: note
    // when the window last came to the front
    let focused = ctx.input(|i| i.viewport().focused != Some(false));
    let came = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(true))));
    if came || (focused && !WAS_FOCUSED.with(|c| c.replace(focused))) {
        FOCUSED_AT.with(|c| c.set(ctx.input(|i| i.time)));
    }
    WAS_FOCUSED.with(|c| c.set(focused));
    let screen = ctx.screen_rect().width();
    if app.house.watch && beside_scene(app) {
        just_watch(ctx, app);
        return;
    }
    app.house.watch = false;
    if app.tab == Tab_::Projects && app.onboarded && !app.draft.open && !app.shift_setup.open {
        crate::projects_ui::frame(ctx, app);
        app.house.was_in = None;
        return;
    }
    let pad = egui::Margin { left: 24.0, right: 24.0, top: 14.0, bottom: 18.0 };
    if beside_scene(app) {
        let side = crate::workside::layout(app, screen);
        let pw = panel_width(app, screen);
        egui::SidePanel::left("text")
            .resizable(false)
            .exact_width(pw)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(BG_PANEL()).inner_margin(pad))
            .show(ctx, |ui| {
                // nothing in the text may push the scene aside
                let mut clip = ui.clip_rect();
                clip.max.x = clip.max.x.min(pw);
                ui.set_clip_rect(clip);
                ui.set_max_width(pw - pad.left - pad.right);
                nav(ui, app);
                ui.add_space(12.0);
                if !app.onboarded {
                    crate::onboarding::panel(ui, app);
                } else if app.draft.open {
                    crate::creator::page(ui, app);
                } else if app.shift_setup.open {
                    crate::nightshift_ui::panel(ui, app);
                } else if app.tab == Tab_::Channels {
                    if !app.house.room_list {
                        room_text(ui, app);
                    } else {
                        rooms_text(ui, app);
                    }
                } else if app.house.in_agent {
                    crate::shell::agent_text(ui, app);
                } else {
                    home_text(ui, app);
                }
            });
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG_PANEL())).show(ctx, |ui| {
            // the scene starts where the text panel ends, always
            let full = ctx.screen_rect();
            let top = ui.max_rect().top();
            let r = Rect::from_min_max(egui::pos2(pw, top), full.max);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
            child.set_clip_rect(r);
            // a notice floats in the scene's sky, clear of the text
            let w = (r.width() - 48.0).min(420.0);
            let slot = match side {
                crate::workside::Layout::Bird => Rect::from_min_size(egui::pos2(r.right() - w - 24.0, r.top() + 20.0), Vec2::new(w, 40.0)),
                // above the work's own buttons, clear of its heading
                crate::workside::Layout::Split(..) => Rect::from_min_size(egui::pos2(r.right() - w - 24.0, r.bottom() - 136.0), Vec2::new(w, 40.0)),
                // beside "Back to the house"
                crate::workside::Layout::One(_) => Rect::from_min_size(egui::pos2(full.right() - 420.0 - 24.0, top + 56.0), Vec2::new(420.0, 36.0)),
            };
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(TOAST_SLOT), slot));
            if !app.onboarded {
                crate::onboarding::scene(&mut child, app);
            } else if app.draft.open {
                crate::creator::preview(&mut child, app);
            } else if app.shift_setup.open {
                home_scene(&mut child, app);
            } else if app.tab == Tab_::Channels {
                room_scene(&mut child, app);
            } else if app.house.in_agent {
                track_zoom(app, crate::activity::now());
                match side {
                    crate::workside::Layout::Bird => agent_scene(&mut child, app),
                    // the room isn't drawn, but its letters still move along
                    crate::workside::Layout::Split(_, run) => {
                        step(&child, app);
                        crate::workside::panel(&mut child, app, run);
                    }
                    crate::workside::Layout::One(_) => step(&child, app),
                }
            } else {
                track_zoom(app, crate::activity::now());
                home_scene(&mut child, app);
            }
            if app.tab == Tab_::Channels || app.draft.open || app.shift_setup.open || !app.onboarded {
                app.house.was_in = None;
            }
        });
        crate::channels::room_sheet(ctx, app);
        return;
    }
    // a page under the menu
    egui::TopBottomPanel::top("page_head")
        .show_separator_line(false)
        .frame(egui::Frame::none().fill(BG_PANEL()).inner_margin(egui::Margin { left: 24.0, right: 24.0, top: 10.0, bottom: 6.0 }))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.set_max_width(ui.available_width());
                nav(ui, app);
            });
            page_tabs(ui, app);
        });
    let own_panes = matches!(app.tab, Tab_::Channels | Tab_::Settings | Tab_::Workflows);
    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(BG_PANEL()).inner_margin(if own_panes { egui::Margin::ZERO } else { egui::Margin::symmetric(24.0, 16.0) }))
        .show(ctx, |ui| match app.tab {
            Tab_::Agents => crate::shell::first_run(ui, app),
            Tab_::Channels => crate::channels::screen(ui, app),
            Tab_::Browser => crate::browser_ui::screen(ui, app),
            Tab_::Tasks => crate::work::screen(ui, app),
            Tab_::Schedule => crate::schedule::screen(ui, app),
            Tab_::Usage => crate::usage::screen(ui, app),
            Tab_::Library => crate::library::screen(ui, app),
            Tab_::Workflows => crate::workflows::screen(ui, app),
            Tab_::Settings => crate::settings::screen(ui, app),
            // drawn whole above
            Tab_::Projects => {}
        });
}

/// One tab under the menu: its word on a soft tile when chosen.
pub(crate) fn tab_word(ui: &mut egui::Ui, word: &str, on: bool) -> egui::Response {
    let font = egui::FontId::new(ts(15.5), crate::theme::strong_family());
    let g = ui.painter().layout_no_wrap(word.to_string(), font, if on { CREAM() } else { FOG() });
    let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 26.0, 40.0), Sense::click());
    if on || resp.hovered() {
        ui.painter().rect_filled(r, egui::Rounding::same(9.0), BG_CARD_HI());
    }
    ui.painter().galley(egui::pos2(r.min.x + 13.0, r.center().y - g.size().y / 2.0), g, if on { CREAM() } else { FOG() });
    crate::widgets::named(ui, &resp, egui::WidgetType::SelectableLabel, word, Some(on));
    resp
}

/// Library's tabs: Skills, Pages, Files & tables, Add-ons (with the
/// agents' browsers), Backups. Two kinds that belong together share a tab,
/// with a quiet switch at its top.
fn library_tabs(ui: &mut egui::Ui, app: &mut App) {
    let page = crate::library::PAGE.with(|c| c.get());
    let browsers = app.tab == Tab_::Browser;
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        // (tab, the page it opens, the pages it holds)
        for (word, opens, holds) in [("Skills", 0u8, &[0u8][..]), ("Pages", 5, &[5][..]), ("Brand voice", 6, &[6][..]), ("Files & tables", 4, &[4, 3][..]), ("Add-ons", 1, &[1][..]), ("Backups", 2, &[2][..])] {
            let on = (app.tab == Tab_::Library && holds.contains(&page)) || (browsers && opens == 1);
            if tab_word(ui, word, on).clicked() && !on {
                app.tab = Tab_::Library;
                crate::library::PAGE.with(|c| c.set(opens));
            }
        }
    });
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top() + 4.0, egui::Stroke::new(1.0_f32, BG_LINE()));
}

/// Settings' sections as words under the menu, like Work and Library, with
/// the settings search at the end of the row.
fn settings_tabs(ui: &mut egui::Ui, app: &mut App) {
    use crate::settings::{HELP, SECTIONS};
    let q = app.settings_query.trim().to_lowercase();
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        let mut shown = 0;
        for (n, (name, _, words)) in SECTIONS.iter().enumerate() {
            let in_help = n == HELP && !q.is_empty() && !crate::help::matching(&q).is_empty();
            if !q.is_empty() && !name.to_lowercase().contains(&q) && !words.contains(q.as_str()) && !in_help {
                continue;
            }
            shown += 1;
            if tab_word(ui, name, app.settings_section == n).clicked() {
                app.settings_section = n;
            }
        }
        if shown == 0 {
            ui.label(RichText::new("No setting matches that.").color(FOG()).size(ts(15.0)));
        }
        // measured against the window, not the row (which may run past it)
        let room = ui.available_width().min(ui.ctx().screen_rect().right() - 24.0 - ui.cursor().left());
        if room < 200.0 + 20.0 + 12.0 + 8.0 {
            ui.end_row();
        } else {
            ui.add_space(12.0);
        }
        egui::Frame::none().fill(crate::theme::BG_CARD()).rounding(crate::theme::R_INNER).inner_margin(egui::Margin::symmetric(10.0, 7.0)).show(ui, |ui| {
            ui.set_width(200.0);
            let s = crate::widgets::add_named_text(
                ui,
                egui::TextEdit::singleline(&mut app.settings_query).desired_width(f32::INFINITY).frame(false).hint_text("Search settings").font(crate::theme::text_font(14.0)),
                "Search settings",
            );
            if crate::macmenu::wants_find(ui.ctx()) {
                s.request_focus();
            }
        });
    });
    // a search that hides the open section moves to the first one it shows
    if !q.is_empty() {
        let ok = |n: usize| {
            let (name, _, words) = SECTIONS[n];
            name.to_lowercase().contains(&q) || words.contains(q.as_str()) || (n == HELP && !crate::help::matching(&q).is_empty())
        };
        if !ok(app.settings_section) {
            if let Some(n) = (0..SECTIONS.len()).find(|&n| ok(n)) {
                app.settings_section = n;
            }
        }
    }
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top() + 4.0, egui::Stroke::new(1.0_f32, BG_LINE()));
}

/// The tabs under the menu for Work and Library.
fn page_tabs(ui: &mut egui::Ui, app: &mut App) {
    let tabs: &[(Tab_, String)] = &match section(app) {
        2 => vec![
            (Tab_::Tasks, "Today".to_string()),
            (Tab_::Schedule, "Schedule".to_string()),
            (Tab_::Workflows, "Workflows".to_string()),
            (Tab_::Usage, format!("Costs, {} today", crate::spend::money(crate::spend::total(&app.spend, crate::spend::Filter { agent: None, from: Some(crate::spend::today()) }).cost))),
        ],
        3 => {
            library_tabs(ui, app);
            return;
        }
        4 => {
            settings_tabs(ui, app);
            return;
        }
        _ => return,
    };
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (tab, word) in tabs {
            let on = app.tab == *tab;
            let font = egui::FontId::new(ts(15.5), crate::theme::strong_family());
            let g = ui.painter().layout_no_wrap(word.clone(), font, if on { CREAM() } else { FOG() });
            let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 26.0, 40.0), Sense::click());
            if on || resp.hovered() {
                ui.painter().rect_filled(r, egui::Rounding::same(9.0), BG_CARD_HI());
            }
            ui.painter().galley(egui::pos2(r.min.x + 13.0, r.center().y - g.size().y / 2.0), g, if on { CREAM() } else { FOG() });
            crate::widgets::named(ui, &resp, egui::WidgetType::SelectableLabel, word, Some(on));
            if resp.clicked() {
                app.tab = *tab;
            }
        }
    });
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top() + 4.0, egui::Stroke::new(1.0_f32, BG_LINE()));
}

/// Just watch: the house fills the window. Anything that needs the person
/// still shows, as a small card in the corner.
fn just_watch(ctx: &egui::Context, app: &mut App) {
    egui::CentralPanel::default().frame(egui::Frame::none().fill(BG_PANEL())).show(ctx, |ui| {
        let full = ui.max_rect();
        track_zoom(app, crate::activity::now());
        if app.house.in_agent {
            agent_scene(ui, app);
        } else {
            home_scene(ui, app);
        }
        let back = Rect::from_min_size(full.min + Vec2::new(18.0, 18.0), Vec2::new(150.0, 44.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(back));
        if pill(&mut child, "Show panels", BG_PANEL(), CREAM()).on_hover_text("Esc").clicked() {
            app.house.watch = false;
        }
    });
    let needs = app.needs();
    if let Some(n) = needs.first().cloned() {
        let screen = ctx.screen_rect();
        let w = 350.0_f32.min(screen.width() - 36.0);
        egui::Area::new(egui::Id::new("watch_ask")).sense(crate::widgets::BLOCK).order(egui::Order::Foreground).fixed_pos(egui::pos2(screen.right() - w - 18.0, screen.bottom() - 18.0 - 170.0)).show(ctx, |ui| {
            ui.set_width(w);
            ask_card(ui, app, &n);
        });
    }
}

#[cfg(test)]
mod visit_tests {
    use super::*;

    /// At every window size, the bird on the card stands above its words
    /// and buttons (the card's padding is 13 points), and its whole flight
    /// starts at its room and ends on the card.
    #[test]
    fn the_bird_never_covers_the_card() {
        for (ww, wh) in [(900.0, 600.0), (1280.0, 820.0), (1600.0, 1000.0), (2560.0, 1440.0)] {
            let side: f32 = (ww * 0.31f32).clamp(320.0, 480.0);
            let card = Rect::from_min_size(egui::pos2(13.0, wh * 0.19), Vec2::new(side - 26.0, 150.0));
            let words = card.shrink(13.0);
            let room = Rect::from_min_size(egui::pos2(side + ww * 0.1, wh * 0.3), Vec2::new(90.0, 120.0));
            let (feet, tall) = flight_at(room, card, 1.0);
            let bird = Rect::from_min_max(egui::pos2(feet.x - VISIT_W / 2.0, feet.y - VISIT_H), feet + Vec2::new(VISIT_W / 2.0, 0.0));
            assert!(bird.bottom() <= words.top(), "{ww}x{wh}: bird {bird:?} over the words {words:?}");
            assert!((tall - ON_CARD).abs() < 0.01);
            assert!(feet.x < card.right() && feet.x > card.left(), "feet on the card");
            let (start, _) = flight_at(room, card, 0.0);
            assert!(room.expand(2.0).contains(start), "flight starts in the room");
            // in between it rises over both, never dips below them
            let (mid, _) = flight_at(room, card, 0.5);
            assert!(mid.y < start.y.max(feet.y));
        }
    }
}
