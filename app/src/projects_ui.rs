//! The Projects page: a street with one house per project, the new-project
//! form and the plan to approve. The dashboard, the report and the sheets
//! are in projects_board.rs, the houses in projects_scene.rs.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use egui::{Color32, Rect, RichText, Sense, Stroke, Ui, Vec2};

use crate::home::{button, face, pill, tab_word};
use crate::icons::{icon_button, Icon};
use crate::model::{App, Tab_};
use crate::project_run::Start;
use crate::projects::*;
use crate::theme::*;
use crate::widgets::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum View {
    #[default]
    Street,
    New,
    One(u64),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Overview,
    List,
    Work,
    Chief,
    Folder,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PlanTab {
    #[default]
    Done,
    Team,
    Files,
    Tools,
    Yours,
    Limits,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sheet {
    #[default]
    None,
    Line(u32),
    Bird(u64),
    Link,
    /// Files whose names look like keys wait for a yes.
    Secret,
    Goal,
    Limit,
    Replan,
    Wrap,
    /// Start the next stage before this one is proven.
    Ahead,
    Forget,
    SaveTeam,
    /// Change a drafted agent before it's made.
    Hire(u64),
    /// Pick someone the person has for a missing skill.
    Cover(u64),
    /// The team is full: pick who makes room for a drafted agent.
    Aside(u64),
}

#[derive(Clone)]
pub struct Form {
    pub goal: String,
    pub name: String,
    pub max_usd: f64,
    pub folder: Option<PathBuf>,
    pub inputs: Vec<Input>,
    pub mode: Mode,
    pub picked: Vec<Member>,
    pub check: CheckIn,
    /// 0: whoever leads by default.
    pub chief: u64,
}

impl Default for Form {
    fn default() -> Self {
        Form { goal: String::new(), name: String::new(), max_usd: 25.0, folder: None, inputs: Vec::new(), mode: Mode::Chief, picked: Vec::new(), check: CheckIn::Milestones, chief: 0 }
    }
}

/// The page's own state. Never saved.
#[derive(Clone, Default)]
pub struct Page {
    pub view: View,
    pub tab: Tab,
    pub plan: PlanTab,
    pub sheet: Sheet,
    pub form: Form,
    /// The message to the chief being written, per project.
    pub say: HashMap<u64, String>,
    /// What's typed on each question that waits.
    pub words: HashMap<u64, String>,
    /// Questions folded open or shut by hand.
    pub folded: HashSet<u64>,
    pub adding: String,
    /// The text box of the sheet that's open.
    pub text: String,
    /// The drafted agent being changed: its name, job and instructions.
    pub hire: (String, String, String),
    /// Drafted agents whose lines (false) or instructions (true) are open.
    pub unfolded: HashSet<(u64, bool)>,
    pub usd: f64,
    pub held: Vec<PathBuf>,
    /// Which three houses the street shows.
    pub page: usize,
    /// Set from outside while a frame may hold this state: back to the street.
    pub home: bool,
}

/// Open one project, from anywhere.
pub fn open(app: &mut App, id: u64) {
    app.tab = Tab_::Projects;
    app.house.watch = false;
    app.projects.ui.view = View::One(id);
    app.projects.ui.tab = Tab::Overview;
    app.projects.ui.sheet = Sheet::None;
}

/// The menu's "Projects": always the street.
pub fn street_view(app: &mut App) {
    app.tab = Tab_::Projects;
    app.projects.ui.home = true;
}

pub fn new_project(app: &mut App) {
    app.tab = Tab_::Projects;
    app.projects.ui.view = View::New;
    app.projects.ui.sheet = Sheet::None;
}

// ------------------------------------------------------------ words

pub(crate) fn rich(s: &str, size: f32, color: Color32) -> RichText {
    RichText::new(s).size(ts(size)).color(color)
}
pub(crate) fn strong(s: &str, size: f32, color: Color32) -> RichText {
    rich(s, size, color).family(strong_family())
}
pub(crate) fn say(ui: &mut Ui, s: RichText) {
    ui.add(egui::Label::new(s).wrap());
}
pub(crate) fn h2(ui: &mut Ui, s: &str) {
    ui.add_space(14.0);
    say(ui, strong(s, 18.0, CREAM()));
    ui.add_space(4.0);
}
pub(crate) fn soft(ui: &mut Ui, s: &str) {
    say(ui, rich(s, 14.5, FOG()));
}
pub(crate) fn body(ui: &mut Ui, s: &str) {
    say(ui, rich(s, 15.5, CREAM()));
}

pub(crate) fn usd(x: f64) -> String {
    if (x - x.round()).abs() < 0.005 {
        format!("${x:.0}")
    } else {
        format!("${x:.2}")
    }
}

pub(crate) fn tokens(t: u64) -> String {
    match t {
        0..=999 => t.to_string(),
        1_000..=999_999 => format!("{}k", t / 1000),
        _ => format!("{:.1}M", t as f64 / 1e6),
    }
}

/// "$9.40 of $25", or tokens for engines with no known price.
pub(crate) fn spent_words(app: &App, p: &Project) -> String {
    let (d, t) = app.project_spent(p);
    let money = format!("${d:.2} of {}", usd(p.max_usd));
    if t > 0 && d < 0.005 {
        format!("{} tokens", tokens(t))
    } else {
        money
    }
}

pub(crate) fn guess_words(g: (f64, u64)) -> String {
    match g {
        (d, 0) => format!("about ${d:.2}"),
        (d, t) if d < 0.005 => format!("about {} tokens", tokens(t)),
        (d, t) => format!("about ${d:.2} and {} tokens", tokens(t)),
    }
}

pub(crate) fn plural(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

fn day(at: i64) -> String {
    const M: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let t = crate::project_files::day_time(at);
    let n = |a: usize, b: usize| t.get(a..b).and_then(|x| x.parse::<usize>().ok()).unwrap_or(1);
    format!("{} {}", n(8, 10), M[n(5, 7).clamp(1, 12) - 1])
}

pub(crate) fn clock(at: i64) -> String {
    let t = crate::project_files::day_time(at);
    if t[..10] == crate::project_files::day_time(crate::mail::now_secs())[..10] {
        t[11..].to_string()
    } else {
        format!("{} {}", day(at), &t[11..])
    }
}

fn why_paused(app: &App, p: &Project) -> String {
    match &p.pause {
        Some(Pause::You) | None => "Paused by you.".into(),
        Some(Pause::Money { .. }) => "Stopped before passing the limit.".into(),
        Some(Pause::Tokens) => "Stopped at the token limit.".into(),
        Some(Pause::Engine { agent, .. }) => format!("{} can't run right now.", app.name_of(*agent)),
        Some(Pause::Team { .. }) => "Someone on the team is gone.".into(),
    }
}

/// The card's big word and the line under it.
pub(crate) fn status(app: &App, p: &Project) -> (String, String) {
    let chief = app.name_of(p.chief);
    let n = p.needs();
    let proven = if p.state == State::Finished { p.score() } else { format!("{} of {} proven", p.proven(), p.counted()) };
    if p.trouble.is_some() {
        return (if p.state.started() { proven } else { "Not planned yet".into() }, format!("{chief} got stuck and needs you."));
    }
    match p.state {
        State::Reading => ("Just started".into(), format!("{chief} is reading the goal.")),
        State::Questions => ("Questions first".into(), format!("{chief} has {} for you.", plural(p.questions.len(), "question", "questions"))),
        State::Planning => ("Almost a plan".into(), format!("{chief} is writing the plan.")),
        State::Plan => ("Plan ready".into(), format!("{chief} is waiting for your yes.")),
        State::Running | State::Paused if n > 0 => (proven, if matches!(p.pause, None | Some(Pause::You)) { format!("{chief} needs you for {}.", plural(n, "thing", "things")) } else { why_paused(app, p) }),
        State::Running if p.not_before > crate::mail::now_secs() => (proven, format!("Waiting for a usage limit until {}.", clock(p.not_before))),
        State::Running => (proven, "Nobody needs you.".into()),
        State::Paused => (proven, why_paused(app, p)),
        State::Reporting => ("All proven".into(), format!("{chief} is writing the report.")),
        State::Finished => ("Finished".into(), format!("{proven}, on {}.", day(p.ended))),
    }
}

/// What an agent is doing in the project, in a few words.
pub(crate) fn doing(p: &Project, agent: u64) -> String {
    let short = |n: u32| crate::truncate(p.item(n).map(|i| i.text.as_str()).unwrap_or(""), 60);
    if let Some(w) = p.waiting.iter().find(|w| w.agent == agent) {
        return if w.kind == crate::browsing::AskKind::SignIn { "Waiting for you to sign in".into() } else { "Waiting for you in its browser".into() };
    }
    if let Some(j) = p.jobs().find(|j| j.agent == agent) {
        return match j.kind {
            JobKind::Questions => "Reading the goal".into(),
            JobKind::Plan => "Writing the plan".into(),
            JobKind::Talk => "Answering you".into(),
            JobKind::Report => "Writing the report".into(),
            JobKind::Try => "Showing that it answers".into(),
            JobKind::Build(n) if p.item(n).is_some_and(|i| i.tries > 0) => format!("Fixing: {}", short(n)),
            JobKind::Build(n) => format!("Building: {}", short(n)),
            JobKind::Test(n) => format!("Testing: {}", short(n)),
        };
    }
    let member = p.member(agent);
    match p.state {
        State::Finished => return "Finished".into(),
        State::Paused => return "Paused".into(),
        s if !s.started() && agent == p.chief && p.needs() > 0 => return "Waiting for you".into(),
        s if !s.started() => return member.map(|m| m.job.clone()).unwrap_or_else(|| "Runs the project".into()),
        _ => {}
    }
    if agent == p.chief {
        return if p.needs() > 0 { "Waiting for you".into() } else { "Following up".into() };
    }
    let mine = |st: &[St]| p.items.iter().any(|i| i.builder == agent && !i.full && st.contains(&i.st));
    if p.open_asks().any(|a| a.agent == agent) {
        "Waiting for you".into()
    } else if member.is_some_and(|m| m.tests && !m.builds) {
        "Nothing to test yet".into()
    } else if mine(&[St::Built]) {
        "Waiting for a test".into()
    } else if mine(&[St::Todo, St::Fix]) {
        "Next in line".into()
    } else {
        "Standing by".into()
    }
}

// ------------------------------------------------------------ small pieces

/// The mark beside a line: a filled tick only for what's proven.
pub(crate) fn mark_at(p: &egui::Painter, r: Rect, s: Shown) {
    let c = r.center();
    let d = r.width() * 0.46;
    let ring = |col: Color32| {
        p.circle_stroke(c, d, Stroke::new(1.8_f32, col));
    };
    let line = |a: (f32, f32), b: (f32, f32), col: Color32| {
        p.line_segment([c + Vec2::new(a.0, a.1) * d, c + Vec2::new(b.0, b.1) * d], Stroke::new(2.0_f32, col));
    };
    let pie = |part: f32, col: Color32| {
        // in slices of a quarter or less, so each is convex
        let slices = (part * 4.0).ceil() as usize;
        for q in 0..slices {
            let mut v = vec![c];
            for k in 0..=8 {
                let u = part * (q as f32 + k as f32 / 8.0) / slices as f32;
                let a = std::f32::consts::TAU * u - std::f32::consts::FRAC_PI_2;
                v.push(c + Vec2::new(a.cos(), a.sin()) * d);
            }
            p.add(egui::Shape::convex_polygon(v, col, Stroke::NONE));
        }
    };
    let tick = |col: Color32| {
        line((-0.42, 0.05), (-0.1, 0.38), col);
        line((-0.1, 0.38), (0.45, -0.32), col);
    };
    match s {
        Shown::Proven => {
            p.circle_filled(c, d, LAUREL());
            tick(BG_PANEL());
        }
        Shown::Recheck => {
            ring(LAUREL());
            tick(LAUREL());
        }
        Shown::NotWorking => {
            p.circle_filled(c, d, CORAL());
            line((-0.32, -0.32), (0.32, 0.32), BG_PANEL());
            line((0.32, -0.32), (-0.32, 0.32), BG_PANEL());
        }
        Shown::NeedsYou => {
            p.circle_filled(c, d, EMBER());
            line((0.0, -0.5), (0.0, 0.12), on_ember());
            p.circle_filled(c + Vec2::new(0.0, 0.45) * d, 1.4, on_ember());
        }
        Shown::WaitingOnYou => {
            ring(FOG());
            line((-0.25, -0.35), (-0.25, 0.35), FOG());
            line((0.25, -0.35), (0.25, 0.35), FOG());
        }
        Shown::Building => {
            ring(BLUE());
            pie(0.5, BLUE());
        }
        Shown::Testing => {
            ring(BLUE());
            pie(0.75, BLUE());
        }
        Shown::NotStarted => ring(FOG()),
        Shown::LeftOut => {
            ring(BG_LINE());
            line((-0.4, 0.0), (0.4, 0.0), FOG());
        }
    }
}

pub(crate) fn mark(ui: &mut Ui, s: Shown) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(ts(20.0)), Sense::hover());
    mark_at(ui.painter(), r, s);
}

pub(crate) fn tint(s: Shown) -> Color32 {
    match s {
        Shown::Proven => LAUREL(),
        Shown::NotWorking => CORAL(),
        Shown::NeedsYou => EMBER(),
        Shown::Building | Shown::Testing => BLUE(),
        _ => FOG(),
    }
}

pub(crate) fn face_of(ui: &mut Ui, app: &App, agent: u64, d: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(d), Sense::hover());
    face_at(ui, app, agent, r);
}
pub(crate) fn face_at(ui: &Ui, app: &App, agent: u64, r: Rect) {
    match app.agent_by_id(agent) {
        Some(a) => face(ui, r, a.seed, a.palette, false),
        None => {
            ui.painter().circle_filled(r.center(), r.width() / 2.0, BG_LINE());
        }
    }
}

/// One line of text cut with "…" to fit `w`.
pub(crate) fn cut(ui: &Ui, s: &str, font: egui::FontId, color: Color32, w: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(s.replace('\n', " "), font, color);
    job.wrap = egui::text::TextWrapping { max_width: w.max(10.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
    ui.painter().layout_job(job)
}
pub(crate) fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(ts(size), strong_family())
}
pub(crate) fn plain(size: f32) -> egui::FontId {
    egui::FontId::proportional(ts(size))
}

/// A choice of a few, wrapped onto more rows when they don't fit.
pub(crate) fn choose<T: Copy + PartialEq>(ui: &mut Ui, name: &str, cur: T, options: &[(T, &str)]) -> Option<T> {
    let mut got = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        for (v, word) in options {
            let on = *v == cur;
            let ink = if on { on_accent() } else { CREAM() };
            let room = (ui.max_rect().width() - 26.0).max(60.0);
            let g = ui.painter().layout(word.to_string(), bold(15.0), ink, room);
            let (r, resp) = ui.allocate_exact_size(g.size() + Vec2::new(26.0, 18.0), Sense::click());
            let fill = if on { AMBER() } else { BG_CARD_HI() };
            ui.painter().rect_filled(r, 10.0, if resp.hovered() && !on { mix(fill, CREAM(), 0.08) } else { fill });
            ui.painter().galley(r.min + Vec2::new(13.0, 9.0), g, ink);
            named(ui, &resp, egui::WidgetType::RadioButton, &format!("{name}: {word}"), Some(on));
            if resp.clicked() {
                got = Some(*v);
            }
        }
    });
    got
}

pub(crate) fn area(ui: &mut Ui, text: &mut String, rows: usize, hint: &str, name: &str) -> egui::Response {
    let r = ui.add(egui::TextEdit::multiline(text).hint_text(hint).desired_rows(rows).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(12.0, 10.0)).font(plain(15.5)));
    name_text(ui, &r, name);
    r
}
pub(crate) fn field(ui: &mut Ui, text: &mut String, hint: &str, name: &str, w: f32) -> egui::Response {
    let r = ui.add(egui::TextEdit::singleline(text).hint_text(hint).desired_width(w).margin(egui::Margin::symmetric(12.0, 10.0)).font(plain(15.5)));
    name_text(ui, &r, name);
    r
}
pub(crate) fn dollars(ui: &mut Ui, v: &mut f64, least: f64) {
    let r = ui.add_sized(Vec2::new(ts(110.0), ts(20.0) + 18.0), egui::DragValue::new(v).range(least..=1000.0).speed(0.25).custom_formatter(|v, _| usd(v)).custom_parser(|s| s.trim().trim_start_matches('$').parse().ok()));
    name_only(ui, &r, "Spend at most, in dollars");
}

/// A block of its own width inside a row.
pub(crate) fn block(ui: &mut Ui, w: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(w);
        ui.spacing_mut().item_spacing.y = 2.0;
        add(ui);
    });
}

/// A row: `left` at its own width, a middle that takes what's there, and
/// `right_w` kept free at the end.
pub(crate) fn row3(ui: &mut Ui, right_w: f32, left: impl FnOnce(&mut Ui), mid: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        left(ui);
        let gap = if right_w > 0.0 { right_w + 12.0 } else { 0.0 };
        let w = (ui.available_width() - gap).max(60.0);
        block(ui, w, mid);
        if right_w > 0.0 {
            right(ui);
        }
    });
}

pub(crate) fn hairline(ui: &mut Ui) {
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, BG_LINE());
    ui.add_space(6.0);
}

/// The scrolling part. The room below it is what the foot took last frame.
pub(crate) fn scrolled(ui: &mut Ui, key: &str, content: impl FnOnce(&mut Ui)) {
    let h = ui.ctx().data(|d| d.get_temp::<f32>(egui::Id::new(("project_foot", key)))).unwrap_or(60.0);
    egui::ScrollArea::vertical().drag_to_scroll(false).id_salt(("project_page", key)).auto_shrink([false, false]).max_height((ui.available_height() - h).max(80.0)).show(ui, |ui| {
        follow_focus(ui);
        ui.set_width(ui.available_width());
        content(ui);
        ui.add_space(12.0);
    });
}

/// The foot, always in sight: measured, so the scrolling part makes room.
pub(crate) fn foot(ui: &mut Ui, key: &str, content: impl FnOnce(&mut Ui)) {
    let id = egui::Id::new(("project_foot", key));
    let h = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(60.0);
    let top = ui.cursor().top();
    content(ui);
    let used = ui.cursor().top() - top + 4.0;
    if (used - h).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(id, used));
        ui.ctx().request_discard("the foot changed height");
    }
}

pub(crate) fn back(ui: &mut Ui, st: &mut Page) {
    if crate::icons::glyph_button(ui, Icon::Back, "All projects", accent_bright(), Color32::TRANSPARENT, true).clicked() {
        st.view = View::Street;
    }
}

/// The chief's face with a title and a line under it.
pub(crate) fn who_head(ui: &mut Ui, app: &App, agent: u64, title: &str, lead: &str) {
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        face_of(ui, app, agent, ts(60.0));
        let w = ui.available_width();
        block(ui, w, |ui| {
            say(ui, strong(title, 28.0, CREAM()));
            say(ui, rich(lead, 16.0, FOG()));
        });
    });
    ui.add_space(8.0);
}

pub(crate) fn tabs<T: Copy + PartialEq>(ui: &mut Ui, cur: &mut T, list: &[(T, String)]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(2.0, 4.0);
        for (v, word) in list {
            if tab_word(ui, word, *cur == *v).clicked() {
                *cur = *v;
            }
        }
    });
    ui.add_space(8.0);
}

/// A switch with its words beside it.
pub(crate) fn said_switch(ui: &mut Ui, on: &mut bool, words: &str) {
    ui.horizontal(|ui| {
        labelled_switch(ui, on, AMBER(), words);
        body(ui, words);
    });
}

/// The main button, dimmed when it can't be used yet.
pub(crate) fn go(ui: &mut Ui, word: &str, ok: bool) -> bool {
    if ok {
        button(ui, word, true).clicked()
    } else {
        pill(ui, word, BG_CARD_HI(), FOG());
        false
    }
}

/// A small soft button whose spoken name says more than its word.
pub(crate) fn little(ui: &mut Ui, word: &str, name: &str) -> egui::Response {
    let g = ui.painter().layout_no_wrap(word.into(), bold(15.0), CREAM());
    let (r, resp) = ui.allocate_exact_size(g.size() + Vec2::new(24.0, 16.0), Sense::click());
    ui.painter().rect_filled(r, 9.0, if resp.hovered() { mix(BG_CARD_HI(), CREAM(), 0.08) } else { BG_CARD_HI() });
    ui.painter().galley(r.center() - g.size() / 2.0, g, CREAM());
    named(ui, &resp, egui::WidgetType::Button, name, None);
    resp
}

// ------------------------------------------------------------ the frame

fn text_width_of(screen: f32) -> f32 {
    720.0_f32.min(screen * 0.55).max(360.0)
}

pub fn frame(ctx: &egui::Context, app: &mut App) {
    let mut st = std::mem::take(&mut app.projects.ui);
    let gone = matches!(st.view, View::One(id) if app.projects.get(id).is_none());
    if std::mem::take(&mut st.home) || gone {
        st.view = View::Street;
        st.sheet = Sheet::None;
    }
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && ctx.memory(|m| m.focused().is_none() && !m.any_popup_open());
    if st.sheet == Sheet::None && esc && !app.palette_open {
        st.view = View::Street;
    }
    match st.view {
        View::Street => street(ctx, app, &mut st),
        _ => beside(ctx, app, &mut st),
    }
    drops(ctx, app, &mut st);
    crate::projects_board::sheet(ctx, app, &mut st);
    if std::mem::take(&mut app.projects.ui.home) {
        st.view = View::Street;
        st.sheet = Sheet::None;
    }
    app.projects.ui = st;
}

/// The menu reaches a little past the margins; what's below it keeps to them.
fn top_nav(ui: &mut Ui, app: &mut App) {
    let r = ui.available_rect_before_wrap();
    let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
    crate::home::nav(&mut bar, app);
    let h = bar.min_rect().height();
    ui.allocate_space(Vec2::new(1.0, h));
}

/// The text on the left, the project's house on the right.
fn beside(ctx: &egui::Context, app: &mut App, st: &mut Page) {
    let pw = text_width_of(ctx.screen_rect().width());
    let pad = egui::Margin { left: 24.0, right: 24.0, top: 14.0, bottom: 14.0 };
    egui::SidePanel::left("text").resizable(false).exact_width(pw).show_separator_line(false).frame(egui::Frame::none().fill(BG_PANEL()).inner_margin(pad)).show(ctx, |ui| {
        let mut clip = ui.clip_rect();
        clip.max.x = clip.max.x.min(pw);
        ui.set_clip_rect(clip);
        ui.set_max_width(pw - pad.left - pad.right);
        top_nav(ui, app);
        ui.add_space(8.0);
        match st.view {
            View::New => new_page(ui, app, st),
            View::One(id) => {
                let Some(p) = app.projects.get(id).cloned() else { return };
                match p.state {
                    State::Reading | State::Planning => waiting_page(ui, app, st, &p),
                    State::Questions => questions_page(ui, app, st, &p),
                    State::Plan => plan_page(ui, app, st, &p),
                    State::Finished => crate::projects_board::finished(ui, app, st, &p),
                    _ => crate::projects_board::dashboard(ui, app, st, &p),
                }
            }
            View::Street => {}
        }
    });
    egui::CentralPanel::default().frame(egui::Frame::none().fill(BG_PANEL())).show(ctx, |ui| {
        let r = Rect::from_min_max(egui::pos2(pw, ui.max_rect().top()), ctx.screen_rect().max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        child.set_clip_rect(r);
        toast_in(ui, r);
        crate::projects_scene::house(&mut child, app, st);
    });
}

/// A short notice floats in the scene's sky, clear of the text.
fn toast_in(ui: &Ui, r: Rect) {
    let w = (r.width() - 48.0).min(420.0);
    let slot = Rect::from_min_size(egui::pos2(r.right() - w - 24.0, r.top() + 16.0), Vec2::new(w, 40.0));
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(crate::home::TOAST_SLOT), slot));
}

// ------------------------------------------------------------ the street

const PER_PAGE: usize = 3;

/// The order on the street: what needs the person, then what's going on,
/// newest first, then what's finished.
pub(crate) fn in_order(app: &App) -> Vec<u64> {
    let mut v: Vec<&Project> = app.projects.list.iter().collect();
    v.sort_by_key(|p| (p.state == State::Finished, p.needs() == 0, -p.made.max(p.ended), std::cmp::Reverse(p.id)));
    v.iter().map(|p| p.id).collect()
}

fn street(ctx: &egui::Context, app: &mut App, st: &mut Page) {
    let ids = in_order(app);
    let pages = ids.len().div_ceil(PER_PAGE).max(1);
    st.page = st.page.min(pages - 1);
    let shown: Vec<u64> = ids.iter().skip(st.page * PER_PAGE).take(PER_PAGE).copied().collect();
    egui::TopBottomPanel::top("projects_head").show_separator_line(false).frame(egui::Frame::none().fill(BG_PANEL()).inner_margin(egui::Margin { left: 24.0, right: 24.0, top: 14.0, bottom: 14.0 })).show(ctx, |ui| {
        top_nav(ui, app);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            // the buttons are measured first, so the words take what's left
            let mut bw = strong_width(ui, "New project", 15.5) + 36.0;
            if pages > 1 {
                bw += strong_width(ui, "Back", 15.5) + strong_width(ui, "More", 15.5) + 72.0 + 16.0;
            }
            let w = ui.available_width() - bw - 24.0;
            block(ui, w, |ui| {
                say(ui, strong("Projects", 32.0, CREAM()));
                say(ui, rich("Each house is a project. The roof is finished when everything in it is proven.", 16.0, FOG()));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if button(ui, "New project", true).clicked() {
                    st.view = View::New;
                }
                if pages > 1 {
                    if st.page + 1 < pages && pill(ui, "More", BG_CARD_HI(), CREAM()).on_hover_text("The next houses on the street").clicked() {
                        st.page += 1;
                    }
                    if st.page > 0 && pill(ui, "Back", BG_CARD_HI(), CREAM()).on_hover_text("The houses before these").clicked() {
                        st.page -= 1;
                    }
                }
            });
        });
    });
    egui::TopBottomPanel::bottom("projects_cards").show_separator_line(false).frame(egui::Frame::none().fill(BG_PANEL())).show(ctx, |ui| {
        if shown.is_empty() {
            egui::Frame::none().inner_margin(egui::Margin::symmetric(24.0, 24.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    let w = ui.available_width().min(ts(640.0));
                    block(ui, w, |ui| {
                        ui.vertical_centered(|ui| {
                            say(ui, strong("This house is waiting for its first project", 20.0, CREAM()));
                            ui.add_space(4.0);
                            say(ui, rich("Give your chief of staff a goal. You approve the plan and the team, they build and test it, and you see each part being proven here.", 15.5, FOG()));
                        });
                    });
                });
            });
            return;
        }
        let w = ui.available_width() / shown.len() as f32;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (k, id) in shown.iter().enumerate() {
                card(ui, app, st, *id, Vec2::new(w, ts(150.0) + 26.0), k > 0);
            }
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::none().fill(BG_PANEL())).show(ctx, |ui| {
        toast_in(ui, ui.max_rect());
        crate::projects_scene::street(ui, app, st, &shown);
    });
}

pub(crate) fn step_inside(st: &mut Page, id: u64) {
    st.view = View::One(id);
    st.tab = Tab::Overview;
    st.plan = PlanTab::Done;
}

fn card(ui: &mut Ui, app: &App, st: &mut Page, id: u64, size: Vec2, edge: bool) {
    let Some(p) = app.projects.get(id) else { return };
    let (big, line) = status(app, p);
    let hot = p.needs() > 0;
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    // the same orange as the name strips on the houses, day and evening
    let (fill, ink, ink2) = if hot { (crate::canvas::hx(0xf26b1d), crate::canvas::hx(0x2a0f00), crate::canvas::hx(0x2a0f00)) } else { (BG_PANEL(), CREAM(), FOG()) };
    ui.painter().rect_filled(r, 0.0, if resp.hovered() { mix(fill, CREAM(), 0.06) } else { fill });
    if edge && !hot {
        ui.painter().vline(r.left(), r.y_range(), Stroke::new(1.0_f32, BG_LINE()));
    }
    let money = if p.state.started() { spent_words(app, p) } else { format!("Up to {}", usd(p.max_usd)) };
    let w = r.width() - 40.0;
    let mut y = r.top() + 16.0;
    for (s, f) in [(&p.name, bold(17.5)), (&big, bold(24.0)), (&line, plain(15.5))] {
        let g = cut(ui, s, f, ink, w);
        let h = g.size().y;
        ui.painter().galley(egui::pos2(r.center().x - g.size().x / 2.0, y), g, ink);
        y += h + 4.0;
    }
    // the crew, overlapping, with the money beside them
    let g = cut(ui, &money, plain(14.5), ink2, w * 0.6);
    let d = ts(32.0);
    let crew: Vec<u64> = std::iter::once(p.chief).chain(p.team.iter().map(|m| m.agent)).take(TEAM_MAX).collect();
    let step = ((w - g.size().x - 12.0 - d) / (crew.len().max(2) - 1) as f32).clamp(6.0, d * 0.78);
    let faces = d + step * (crew.len() - 1) as f32;
    let x = r.center().x - (faces + 12.0 + g.size().x) / 2.0;
    let cy = r.bottom() - 16.0 - d / 2.0;
    for (k, a) in crew.iter().enumerate() {
        face_at(ui, app, *a, Rect::from_center_size(egui::pos2(x + d / 2.0 + step * k as f32, cy), Vec2::splat(d)));
    }
    ui.painter().galley(egui::pos2(x + faces + 12.0, cy - g.size().y / 2.0), g, ink2);
    named(ui, &resp, egui::WidgetType::Button, &format!("{}. {big}. {line} {money}", p.name), None);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        step_inside(st, id);
    }
}

// ------------------------------------------------------------ a new project

pub(crate) const CHECKS: [(CheckIn, &str); 3] = [(CheckIn::EveryStep, "Every step"), (CheckIn::Milestones, "At milestones"), (CheckIn::OnlyStuck, "Only when stuck")];

pub(crate) fn check_words(c: CheckIn) -> &'static str {
    match c {
        CheckIn::EveryStep => "Nothing goes on after a proven part until you say so.",
        CheckIn::Milestones => "The work stops at the first version you can try, and whenever it needs you.",
        CheckIn::OnlyStuck => "You hear about it when something needs you. The first version you can try is shown, but the work doesn't wait.",
    }
}

fn new_page(ui: &mut Ui, app: &mut App, st: &mut Page) {
    let default = app.likely_chief();
    let ok = |id: u64| app.agent_by_id(id).is_some_and(|a| !a.archived && a.provider.is_real());
    if !ok(st.form.chief) {
        st.form.chief = default.unwrap_or(0);
    }
    let name = app.name_of(st.form.chief);
    scrolled(ui, "new", |ui| {
        back(ui, st);
        say(ui, strong("What should be done?", 30.0, CREAM()));
        if default.is_none() {
            ui.add_space(8.0);
            needs_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                body(ui, "A project needs agents that run on Claude, Codex or another real engine, and there are none yet.");
                ui.add_space(6.0);
                if button(ui, "Make an agent", true).clicked() {
                    crate::creator::open_draft(app);
                }
            });
            return;
        }
        say(ui, rich(&format!("Give {name}, your chief of staff, a goal. You get a plan to approve before anyone starts."), 16.0, FOG()));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let g = ui.painter().layout_no_wrap("Led by".into(), plain(15.0), FOG());
            let (r, _) = ui.allocate_exact_size(Vec2::new(g.size().x, ui.spacing().interact_size.y.max(g.size().y)), Sense::hover());
            ui.painter().galley(r.left_center() - Vec2::new(0.0, g.size().y / 2.0), g, FOG());
            let list: Vec<(u64, String, String)> = app.agents.iter().filter(|a| !a.archived && a.provider.is_real()).map(|a| (a.id, a.name.clone(), a.role.clone())).collect();
            let c = egui::ComboBox::from_id_salt("project_chief").selected_text(rich(&name, 15.0, CREAM())).width(ts(170.0)).show_ui(ui, |ui| {
                for (id, n, role) in &list {
                    ui.selectable_value(&mut st.form.chief, *id, rich(&format!("{n}, {}", crate::truncate(role, 40)), 14.5, CREAM()));
                }
            });
            name_only(ui, &c.response, "Who leads the project");
        });
        let chief = st.form.chief;
        st.form.picked.retain(|m| m.agent != chief);
        h2(ui, "The goal");
        area(ui, &mut st.form.goal, 3, "A small online shop for my mugs. People can pick one, pay by card and get an email with their order.", "The goal");
        ui.add_space(8.0);
        let half = (ui.available_width() - 14.0) / 2.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            block(ui, half, |ui| {
                say(ui, strong("Project name", 15.0, CREAM()));
                ui.add_space(2.0);
                field(ui, &mut st.form.name, "Mug shop", "Project name", half - 24.0);
            });
            block(ui, half, |ui| {
                say(ui, strong("Spend at most", 15.0, CREAM()));
                ui.add_space(2.0);
                dollars(ui, &mut st.form.max_usd, 0.5);
            });
        });
        h2(ui, "Where should the work go?");
        let own = st.form.folder.is_some();
        match choose(ui, "Where the work goes", own, &[(false, "A new folder"), (true, "A folder I have")]) {
            Some(true) => pick_home(app, st),
            Some(false) => st.form.folder = None,
            None => {}
        }
        ui.add_space(6.0);
        let path = st.form.folder.clone().unwrap_or_else(|| crate::project_files::free_folder(if st.form.name.trim().is_empty() { "project" } else { &st.form.name }));
        path_line(ui, &crate::project_files::show(&path));
        soft(ui, if own { "Rookery copies what's there first, so you can go back to how it was. Press \u{201c}A folder I have\u{201d} again to choose another." } else { "Agents can only change files in here, and you can undo what they change." });
        h2(ui, "What should they start from?");
        files_box(ui, app, st, None);
        h2(ui, "Who picks the team?");
        pickers(ui, app, st, &name);
        h2(ui, &format!("How often should {name} check in?"));
        if let Some(c) = choose(ui, "Check in", st.form.check, &CHECKS) {
            st.form.check = c;
        }
        ui.add_space(4.0);
        soft(ui, check_words(st.form.check));
    });
    if default.is_none() {
        return;
    }
    let why = if st.form.goal.trim().is_empty() {
        Some("Write the goal first.")
    } else if st.form.mode == Mode::Mine && st.form.picked.is_empty() {
        Some("Pick at least one agent.")
    } else {
        None
    };
    let mut start = false;
    foot(ui, "new", |ui| {
        hairline(ui);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                start = go(ui, "Continue", why.is_none());
                if let Some(w) = why {
                    ui.add_space(8.0);
                    ui.label(rich(w, 14.5, FOG()));
                }
            });
        });
    });
    if start {
        let f = st.form.clone();
        let s = Start { name: f.name, goal: f.goal, chief: f.chief, mode: f.mode, picked: if f.mode == Mode::Chief { Vec::new() } else { f.picked }, check: f.check, max_usd: f.max_usd, folder: f.folder, inputs: f.inputs };
        match app.start_project(s) {
            Ok(id) => {
                st.form = Form::default();
                step_inside(st, id);
            }
            Err(e) => app.note_for_you(e),
        }
    }
}

fn pick_home(app: &mut App, st: &mut Page) {
    if let Some(f) = rfd::FileDialog::new().set_title("Which folder should they work in?").pick_folder() {
        match crate::project_files::folder_problem(&f) {
            None => st.form.folder = Some(f),
            Some(why) => app.note_for_you(why),
        }
    }
}

pub(crate) fn path_line(ui: &mut Ui, path: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(ts(20.0)), Sense::hover());
        kind_icon(ui.painter(), r, InputKind::Folder, "", FOG());
        let g = cut(ui, path, bold(15.5), CREAM(), ui.available_width());
        let (r, resp) = ui.allocate_exact_size(g.size(), Sense::hover());
        ui.painter().galley(r.min, g, CREAM());
        resp.on_hover_text(path);
    });
}

/// What an agent would do here, guessed from its role: (builds, tests).
pub(crate) fn guess_part(role: &str) -> (bool, bool) {
    let r = role.to_lowercase();
    let tests = ["test", "review", "check", "quality", "proof", "audit", "research"].iter().any(|w| r.contains(w)) || r.split_whitespace().any(|w| w == "qa");
    (!tests, tests)
}

pub(crate) fn as_member(app: &App, agent: u64, mine: bool) -> Member {
    let role = app.agent_by_id(agent).map(|a| a.role.clone()).unwrap_or_default();
    let (builds, tests) = guess_part(&role);
    Member { agent, job: part_words(tests).into(), builds, tests, mine }
}
pub(crate) fn part_words(tests: bool) -> &'static str {
    if tests {
        "Tests, and builds nothing"
    } else {
        "Builds"
    }
}

fn pickers(ui: &mut Ui, app: &App, st: &mut Page, chief: &str) {
    let picks = format!("{chief} picks");
    if let Some(m) = choose(ui, "Who picks the team", st.form.mode, &[(Mode::Chief, picks.as_str()), (Mode::Mine, "I pick"), (Mode::Mix, "A mix")]) {
        st.form.mode = m;
    }
    ui.add_space(4.0);
    soft(
        ui,
        &match st.form.mode {
            Mode::Chief => format!("{chief} chooses who's needed and tells you why."),
            Mode::Mine => format!("Tick who you want. {chief} can only use those, and says so if a skill is missing."),
            Mode::Mix => format!("Keep the ones you want. {chief} fills in the rest."),
        },
    );
    if st.form.mode == Mode::Chief {
        return;
    }
    let chief_id = st.form.chief;
    if !app.projects.teams.is_empty() {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            ui.label(rich("Saved teams", 14.5, FOG()));
            for t in &app.projects.teams {
                if little(ui, &t.name, &format!("Use the saved team {}", t.name)).clicked() {
                    st.form.picked = t.members.iter().filter(|m| m.agent != chief_id && app.agent_by_id(m.agent).is_some_and(|a| !a.archived && a.provider.is_real())).take(TEAM_MAX - 1).cloned().collect();
                }
            }
        });
    }
    ui.add_space(4.0);
    let full = st.form.picked.len() + 1 >= TEAM_MAX;
    let mut flip = None;
    for a in app.agents.iter().filter(|a| a.id != chief_id && !a.archived && a.provider.is_real()) {
        let on = st.form.picked.iter().any(|m| m.agent == a.id);
        if tick_row(ui, app, a.id, &a.name, &a.role, on, on || !full) {
            flip = Some((a.id, on));
        }
    }
    match flip {
        Some((id, true)) => st.form.picked.retain(|m| m.agent != id),
        Some((id, false)) => st.form.picked.push(as_member(app, id, true)),
        None => {}
    }
    soft(ui, &format!("Six fit in a house, {chief} included."));
}

/// A whole row that ticks: face, name, role, box.
fn tick_row(ui: &mut Ui, app: &App, id: u64, name: &str, role: &str, on: bool, free: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ts(44.0) + 10.0), Sense::click());
    if resp.hovered() && free {
        ui.painter().rect_filled(r, 10.0, BG_CARD_HI());
    }
    let d = ts(38.0);
    face_at(ui, app, id, Rect::from_center_size(egui::pos2(r.left() + 8.0 + d / 2.0, r.center().y), Vec2::splat(d)));
    two_lines(ui, Rect::from_min_max(egui::pos2(r.left() + 20.0 + d, r.top()), egui::pos2(r.right() - 48.0, r.bottom())), name, role, if free { CREAM() } else { FOG() });
    let bx = Rect::from_center_size(egui::pos2(r.right() - 24.0, r.center().y), Vec2::splat(ts(22.0)));
    if on {
        ui.painter().rect_filled(bx, 6.0, AMBER());
        crate::icons::draw(ui.painter(), bx.shrink(3.0), Icon::Check, on_accent(), 1.2);
    } else {
        ui.painter().rect_stroke(bx, 6.0, Stroke::new(1.6_f32, if free { FOG() } else { BG_LINE() }));
    }
    named(ui, &resp, egui::WidgetType::Checkbox, &format!("{name}, {role}"), Some(on));
    resp.clicked() && free
}

/// A name and a line under it, each cut to one line, centred up and down.
pub(crate) fn two_lines(ui: &Ui, r: Rect, name: &str, line: &str, ink: Color32) {
    let a = cut(ui, name, bold(16.0), ink, r.width());
    let b = cut(ui, line, plain(14.5), FOG(), r.width());
    let ah = a.size().y;
    let top = r.center().y - (ah + b.size().y) / 2.0;
    ui.painter().galley(egui::pos2(r.left(), top), a, ink);
    ui.painter().galley(egui::pos2(r.left(), top + ah), b, FOG());
}

// ------------------------------------------------------------ files

/// A small drawing for each kind of thing the person can add.
pub(crate) fn kind_icon(p: &egui::Painter, r: Rect, kind: InputKind, word: &str, col: Color32) {
    let s = Stroke::new((r.width() * 0.08).max(1.3), col);
    let at = |x: f32, y: f32| r.min + Vec2::new(x, y) * r.width();
    let poly = |v: &[(f32, f32)], closed: bool| {
        let pts: Vec<egui::Pos2> = v.iter().map(|q| at(q.0, q.1)).collect();
        p.add(if closed { egui::Shape::closed_line(pts, s) } else { egui::Shape::line(pts, s) });
    };
    let w = word.to_lowercase();
    if kind == InputKind::Folder {
        poly(&[(0.1, 0.24), (0.38, 0.24), (0.48, 0.35), (0.9, 0.35), (0.9, 0.8), (0.1, 0.8)], true);
    } else if kind == InputKind::Link {
        poly(&[(0.42, 0.6), (0.28, 0.74), (0.18, 0.64), (0.18, 0.56), (0.36, 0.38), (0.48, 0.42)], false);
        poly(&[(0.58, 0.4), (0.72, 0.26), (0.82, 0.36), (0.82, 0.44), (0.64, 0.62), (0.52, 0.58)], false);
    } else if w.contains("picture") {
        p.rect_stroke(Rect::from_min_max(at(0.1, 0.2), at(0.9, 0.8)), 2.0, s);
        poly(&[(0.16, 0.72), (0.38, 0.48), (0.54, 0.64), (0.66, 0.52), (0.84, 0.7)], false);
    } else if w.contains("sheet") {
        p.rect_stroke(Rect::from_min_max(at(0.12, 0.16), at(0.88, 0.84)), 2.0, s);
        poly(&[(0.12, 0.4), (0.88, 0.4)], false);
        poly(&[(0.12, 0.62), (0.88, 0.62)], false);
        poly(&[(0.4, 0.16), (0.4, 0.84)], false);
    } else if w.contains("sound") || w.contains("video") {
        p.circle_stroke(r.center(), r.width() * 0.38, s);
        poly(&[(0.42, 0.34), (0.68, 0.5), (0.42, 0.66)], true);
    } else if w.contains("code") {
        poly(&[(0.34, 0.28), (0.12, 0.5), (0.34, 0.72)], false);
        poly(&[(0.66, 0.28), (0.88, 0.5), (0.66, 0.72)], false);
    } else {
        poly(&[(0.24, 0.12), (0.58, 0.12), (0.78, 0.32), (0.78, 0.88), (0.24, 0.88)], true);
    }
}

/// What the person gave: each with what it's for, a folder's switch, and an
/// X, then the buttons. `None` is the form of a new project.
pub(crate) fn files_box(ui: &mut Ui, app: &mut App, st: &mut Page, project: Option<&Project>) {
    let list: Vec<Input> = project.map(|p| p.inputs.clone()).unwrap_or_else(|| st.form.inputs.clone());
    let (mut drop, mut flip) = (None, None);
    let r = egui::Frame::none().inner_margin(egui::Margin::symmetric(16.0, 14.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for (k, x) in list.iter().enumerate() {
            let sw = if x.kind == InputKind::Folder { strong_width(ui, "May change", 15.0) + 36.0 } else { 0.0 };
            row3(
                ui,
                sw + 32.0,
                |ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(ts(22.0)), Sense::hover());
                    kind_icon(ui.painter(), r, x.kind, crate::project_files::kind_word(&x.name), FOG());
                },
                |ui| {
                    say(ui, strong(&x.name, 15.5, CREAM()));
                    let reading = project.filter(|p| p.chief_job.is_some() && x.used_for.is_empty());
                    let about = x.about.trim_end_matches('.');
                    soft(
                        ui,
                        &match reading {
                            _ if !x.used_for.is_empty() => format!("{about}. {}", x.used_for),
                            Some(p) => format!("{about}. {} is reading it\u{2026}", app.name_of(p.chief)),
                            None => about.to_string(),
                        },
                    );
                },
                |ui| {
                    if x.kind == InputKind::Folder {
                        let word = if x.may_change { "May change" } else { "Look only" };
                        let tip = if x.may_change { "They work in your folder itself, and a copy from before is kept. Press for \u{201c}Look only\u{201d}." } else { "They get a copy to read, and your folder stays as it is. Press for \u{201c}May change\u{201d}." };
                        ui.allocate_ui_with_layout(Vec2::new(sw - 12.0, 36.0), egui::Layout::right_to_left(egui::Align::Min), |ui| {
                            ui.set_width(sw - 12.0);
                            if little(ui, word, &format!("{}: {word}. Press to switch", x.name)).on_hover_text(tip).clicked() {
                                flip = Some(k);
                            }
                        });
                    }
                    if icon_button(ui, Icon::Cross, FOG(), 32.0, &format!("Remove {}", x.name)).clicked() {
                        drop = Some(k);
                    }
                },
            );
            hairline(ui);
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            if button(ui, "Add files", false).clicked() {
                pick_files(app, st);
            }
            if button(ui, "Add a folder", false).clicked() {
                if let Some(f) = rfd::FileDialog::new().set_title("Add a folder").pick_folder() {
                    give(app, st, vec![f], false);
                }
            }
            if button(ui, "Add a link", false).clicked() {
                st.text.clear();
                st.sheet = Sheet::Link;
            }
        });
        ui.add_space(4.0);
        soft(ui, "Or drop them here. Pictures, PDFs, spreadsheets, documents, code, sound and video all work.");
    });
    dashed(ui.painter(), r.response.rect.shrink(1.0));
    if let Some(k) = drop {
        match project {
            None => {
                st.form.inputs.remove(k);
            }
            Some(p) => app.project_take_back(p.id, k),
        }
    }
    if let Some(k) = flip {
        let done = match project {
            None => {
                let x = &mut st.form.inputs[k];
                match crate::project_files::folder_problem(std::path::Path::new(&x.from)).filter(|_| !x.may_change) {
                    Some(why) => Err(why),
                    None => {
                        x.may_change = !x.may_change;
                        Ok(())
                    }
                }
            }
            Some(p) => app.project_folder_mode(p.id, k),
        };
        if let Err(e) = done {
            app.note_for_you(e);
        }
    }
}

fn dashed(p: &egui::Painter, r: Rect) {
    let q = 12.0;
    let mut pts = Vec::new();
    for (cx, cy, a0) in [(r.right() - q, r.top() + q, -90.0f32), (r.right() - q, r.bottom() - q, 0.0), (r.left() + q, r.bottom() - q, 90.0), (r.left() + q, r.top() + q, 180.0)] {
        for k in 0..=6 {
            let a = (a0 + 15.0 * k as f32).to_radians();
            pts.push(egui::pos2(cx + a.cos() * q, cy + a.sin() * q));
        }
    }
    pts.push(pts[0]);
    p.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5_f32, BG_LINE()), 7.0, 5.0));
}

pub(crate) fn pick_files(app: &mut App, st: &mut Page) {
    if let Some(f) = rfd::FileDialog::new().set_title("Add files to the project").pick_files() {
        give(app, st, f, false);
    }
}

/// Add what was picked or dropped. Names that look like keys wait for a yes.
pub(crate) fn give(app: &mut App, st: &mut Page, paths: Vec<PathBuf>, secret_ok: bool) {
    let mut ok = Vec::new();
    let mut bad = None;
    for f in paths {
        match crate::project_files::look_at(&f, secret_ok) {
            Ok(i) => ok.push(i),
            Err(e) if e.starts_with("secret:") => {
                st.held.push(f);
                st.sheet = Sheet::Secret;
            }
            Err(e) => bad = Some(e),
        }
    }
    add(app, st, ok);
    if let Some(e) = bad {
        app.note_for_you(e);
    }
}

pub(crate) fn add(app: &mut App, st: &mut Page, new: Vec<Input>) {
    if new.is_empty() {
        return;
    }
    let word = if new.len() == 1 { new[0].name.clone() } else { format!("{} things", new.len()) };
    if let View::One(id) = st.view {
        match app.project_give(id, new) {
            Ok(()) => app.say(format!("{word} added")),
            Err(e) => app.say(e),
        }
        return;
    }
    let n = st.form.inputs.len();
    for x in new {
        if !st.form.inputs.iter().any(|y| y.from == x.from) {
            st.form.inputs.push(x);
        }
    }
    app.say(if st.form.inputs.len() > n { format!("{word} added") } else { "That's already added".into() });
}

/// Files dragged onto the window go to the project in view.
fn drops(ctx: &egui::Context, app: &mut App, st: &mut Page) {
    let takes = match st.view {
        View::New => true,
        View::One(id) => app.projects.get(id).is_some_and(|p| p.state != State::Finished),
        View::Street => false,
    };
    if !takes || st.sheet != Sheet::None {
        return;
    }
    let screen = ctx.screen_rect();
    let over = Rect::from_min_max(screen.min, egui::pos2(text_width_of(screen.width()), screen.bottom()));
    let got = crate::roomfiles::drop_zone(ctx, over, "Drop to add to the project", "Files, folders or pictures. Yours stay as they are.");
    if !got.is_empty() {
        give(app, st, got, false);
    }
}

// ------------------------------------------------------------ before the plan

/// Something the chief couldn't do, with a way on.
pub(crate) fn trouble_card(ui: &mut Ui, app: &mut App, p: &Project) {
    let Some(t) = &p.trouble else { return };
    needs_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        say(ui, strong(&format!("{} got stuck", app.name_of(p.chief)), 17.0, CREAM()));
        body(ui, t);
        ui.add_space(6.0);
        if button(ui, "Try again", true).clicked() {
            app.project_retry(p.id);
        }
    });
    ui.add_space(10.0);
}

fn change_goal(ui: &mut Ui, st: &mut Page, p: &Project) {
    if button(ui, "Change the goal", false).clicked() {
        st.text = p.goal.clone();
        st.sheet = Sheet::Goal;
    }
}

fn waiting_page(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    let chief = app.name_of(p.chief);
    scrolled(ui, "waiting", |ui| {
        back(ui, st);
        who_head(ui, app, p.chief, &p.name, &if p.trouble.is_some() {
            "Nothing you gave is lost.".to_string()
        } else if p.state == State::Planning && p.resent > 0 {
            format!("{chief} is splitting the plan into smaller parts, so the riskiest one is proven first.")
        } else if p.state == State::Planning { format!("{chief} is writing the plan. Nothing starts until you approve it.") } else { format!("{chief} is reading the goal, and asks if something is unclear.") });
        trouble_card(ui, app, p);
        if p.trouble.is_none() {
            ui.horizontal(|ui| {
                if !app.calm_now() {
                    ui.add(egui::Spinner::new().size(ts(16.0)).color(AMBER()));
                }
                let s = p.chief_job.as_ref().map(|j| (crate::mail::now_secs() - j.at).max(0)).unwrap_or(0);
                let waits = p.chief_job.as_ref().is_some_and(|j| crate::project_run::in_line(app, j) == Some(crate::model::QueueState::Waiting));
                let words = if waits && s > 5 {
                    format!("{chief} finishes something else first")
                } else if s < 60 {
                    "Usually a minute or two".into()
                } else {
                    format!("{} so far", plural((s / 60) as usize, "minute", "minutes"))
                };
                ui.label(rich(&words, 15.5, FOG()));
            });
        }
        h2(ui, "The goal");
        body(ui, &p.goal);
    });
    foot(ui, "waiting", |ui| {
        hairline(ui);
        ui.horizontal_wrapped(|ui| {
            change_goal(ui, st, p);
            if button(ui, "Take it off the street", false).clicked() {
                st.sheet = Sheet::Forget;
            }
        });
    });
}

fn questions_page(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    let chief = app.name_of(p.chief);
    let title = match p.questions.len() {
        1 => "One question first",
        2 => "Two questions first",
        3 => "Three questions first",
        _ => "A few questions first",
    };
    scrolled(ui, "questions", |ui| {
        back(ui, st);
        who_head(ui, app, p.chief, title, &format!("{chief} asks before planning, so the plan fits."));
        trouble_card(ui, app, p);
        for (k, q) in p.questions.iter().enumerate() {
            h2(ui, &q.text);
            let opts: Vec<(usize, &str)> = q.options.iter().enumerate().map(|(i, s)| (i, s.as_str())).collect();
            let cur = q.options.iter().position(|o| *o == q.answer).unwrap_or(usize::MAX);
            let mut answer = choose(ui, &q.text, cur, &opts).map(|v| q.options[v].clone());
            ui.add_space(6.0);
            let mut own = if cur == usize::MAX { q.answer.clone() } else { String::new() };
            if field(ui, &mut own, "Or say it in your own words", &format!("Your own answer to: {}", q.text), ui.available_width() - 24.0).changed() {
                answer = Some(own);
            }
            if let (Some(a), Some(q)) = (answer, app.projects.get_mut(p.id).and_then(|p| p.questions.get_mut(k))) {
                q.answer = a;
            }
        }
    });
    foot(ui, "questions", |ui| {
        hairline(ui);
        let all = p.questions.iter().all(|q| !q.answer.trim().is_empty());
        ui.horizontal(|ui| {
            change_goal(ui, st, p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let r = button(ui, if all { "Write the plan" } else { "Skip and plan" }, true);
                let r = if all { r } else { r.on_hover_text(format!("{chief} decides what you leave open. You still approve the plan.")) };
                if r.clicked() {
                    app.questions_done(p.id);
                }
            });
        });
    });
}

// ------------------------------------------------------------ the plan

fn plan_page(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    let chief = app.name_of(p.chief);
    let n = p.items.len();
    let gaps = p.gaps();
    let gap = gaps.iter().any(|g| g.0) || !p.hires.is_empty();
    let unmet = p.unmet().count();
    let stop = gap || p.trying() || p.commands_open();
    let key = format!("plan{}", st.plan as u8);
    scrolled(ui, &key, |ui| {
        back(ui, st);
        who_head(ui, app, p.chief, &format!("Plan for {}", p.name), "Nothing starts until you approve it.");
        trouble_card(ui, app, p);
        tabs(ui, &mut st.plan, &[(PlanTab::Done, format!("Done means {n}")), (PlanTab::Team, format!("Team {}", p.team.len() + 1)), (PlanTab::Files, format!("Files {}", p.inputs.len())), (PlanTab::Tools, match unmet + p.commands_open() as usize { 0 => "Tools".into(), k => format!("Tools {k}") }), (PlanTab::Yours, format!("Your part {}", p.yours.len() + 1)), (PlanTab::Limits, "Limits".into())]);
        match st.plan {
            PlanTab::Done => plan_done(ui, app, st, p),
            PlanTab::Team => plan_team(ui, app, st, p, &gaps),
            PlanTab::Files => {
                body(ui, &if p.inputs.is_empty() { format!("You haven't given {chief} anything to start from. That's fine, but pictures, prices or texts would have to be made up.") } else { format!("{chief} has looked at what you gave, and this is what each one is for.") });
                ui.add_space(8.0);
                files_box(ui, app, st, Some(p));
            }
            PlanTab::Tools => plan_tools(ui, app, p),
            PlanTab::Yours => plan_yours(ui, app, p),
            PlanTab::Limits => plan_limits(ui, app, p),
        }
    });
    foot(ui, &key, |ui| {
        hairline(ui);
        let words = if !p.hires.is_empty() { if p.hires.len() == 1 { format!("{chief} wants a new agent. Decide under Team.") } else { format!("{chief} wants {} new agents. Decide under Team.", p.hires.len()) } } else if gap {
            "The team has a gap.".to_string()
        } else if p.commands_open() {
            "Choose about commands first.".into()
        } else if p.trying() {
            "Rookery is trying what they need.".into()
        } else if unmet > 0 {
            format!("{} they need {} there yet.{}", plural(unmet, "thing", "things"), if unmet == 1 { "isn't" } else { "aren't" }, if st.plan == PlanTab::Tools { "" } else { " See Tools." })
        } else { match app.fits(p).len() { 0 => format!("{n} things to prove, {}, up to {}", plural(p.team.len() + 1, "agent", "agents"), usd(p.max_usd)), k => format!("{} about the team. See Team.", plural(k, "remark", "remarks")) } };
        let col = if stop || unmet > 0 { EMBER() } else { FOG() };
        // one press leads to the choice that's still open
        let word = if !gap && p.commands_open() && st.plan != PlanTab::Tools { "Choose about commands" } else if unmet > 0 && !stop { "Approve anyway" } else { "Approve and start" };
        let beside = ui.available_width() - strong_width(ui, word, 15.5) - strong_width(ui, "Ask for changes", 15.5) > ts(130.0) + 110.0;
        if !beside {
            say(ui, rich(&words, 15.0, col));
        }
        let mut start = false;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                start = go(ui, word, !stop || word == "Choose about commands");
                if button(ui, "Ask for changes", false).clicked() {
                    st.text.clear();
                    st.sheet = Sheet::Replan;
                }
                if beside {
                    let w = ui.available_width();
                    ui.allocate_ui_with_layout(Vec2::new(w, 44.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_width(w);
                        say(ui, rich(&words, 15.0, col));
                    });
                }
            });
        });
        if start && word == "Choose about commands" {
            st.plan = PlanTab::Tools;
        } else if start {
            match if unmet > 0 { app.approve_anyway(p.id) } else { app.approve_project(p.id) } {
                Ok(()) => st.tab = Tab::Overview,
                Err(e) => app.note_for_you(e),
            }
        }
    });
}

fn plan_done(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    let chief = app.name_of(p.chief);
    body(ui, &format!("It's finished when all {} of these are proven. Change any line, or add your own.", p.items.len()));
    if p.staged() {
        soft(ui, "Stage 1 proves the hardest part first. Nothing in a later stage starts until the one before it is proven.");
    }
    ui.add_space(8.0);
    let mut remove = None;
    let mut stage = 0;
    for i in &p.items {
        if p.staged() && i.stage != stage {
            stage = i.stage;
            h2(ui, &format!("Stage {stage}: {}", p.stage_name(stage)));
        }
        row3(
            ui,
            32.0,
            |ui| {
                ui.vertical(|ui| {
                    ui.add_space(5.0);
                    mark(ui, Shown::NotStarted);
                });
            },
            |ui| {
                let mut t = i.text.clone();
                let r = ui.add(egui::TextEdit::multiline(&mut t).desired_rows(1).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(8.0, 5.0)).font(bold(16.0)));
                name_text(ui, &r, &format!("Line {}", i.n));
                if r.changed() {
                    if let Some(x) = app.projects.get_mut(p.id).and_then(|p| p.item_mut(i.n)) {
                        x.text = t.replace('\n', " ");
                        // the test was written for the old words
                        x.test = String::new();
                    }
                }
                let who = if i.judge {
                    "Nobody can measure this one, so you say when it's right.".to_string()
                } else if i.tester == 0 {
                    "Nobody can test this yet.".into()
                } else if i.test.trim().is_empty() {
                    format!("{} works out how to test it from your words.", app.name_of(i.tester))
                } else {
                    format!("Tested by {}: {}", app.name_of(i.tester), i.test)
                };
                egui::Frame::none().inner_margin(egui::Margin { left: 8.0, right: 0.0, top: 2.0, bottom: 0.0 }).show(ui, |ui| {
                    soft(ui, &who);
                    if p.goes_without_commands(i.n) {
                        say(ui, rich(&format!("{}.", sentence_case(NEEDS_COMMANDS)), 14.5, EMBER()));
                    }
                    if let Some(t) = p.unmet_for(i.n).filter(|t| t.agent != 0) {
                        say(ui, rich(&format!("{} needs {}: {}. See Tools.", app.name_of(t.agent), t.need.words(), t.found.words().to_lowercase()), 14.5, EMBER()));
                    }
                    if crate::project_stages::holds_many(&i.text) {
                        say(ui, rich("This holds many things at once, so one of them can keep the whole line from being proven.", 14.5, EMBER()));
                        ui.add_space(4.0);
                        if little(ui, &format!("Ask {chief} to split it"), &format!("Ask {chief} to split line {}", i.n)).clicked() {
                            st.text = format!("Split this line into lines that are each proven on their own: {}", i.text);
                            st.sheet = Sheet::Replan;
                        }
                    }
                    if i.full || i.early {
                        say(ui, strong(if i.full { "Always last" } else { "The first version you can try" }, 14.5, CREAM()));
                    }
                });
            },
            |ui| {
                if !i.full && icon_button(ui, Icon::Cross, FOG(), 32.0, &format!("Remove: {}", crate::truncate(&i.text, 60))).clicked() {
                    remove = Some(i.n);
                }
            },
        );
        ui.add_space(10.0);
    }
    if let (Some(n), Some(q)) = (remove, app.projects.get_mut(p.id)) {
        q.items.retain(|i| i.n != n);
        q.no_longer_needs(n);
        for y in &mut q.yours {
            y.items.retain(|x| *x != n);
        }
        q.tidy_stages();
    }
    if p.items.len() < ITEMS_MAX {
        let bw = strong_width(ui, "Add", 15.5) + 36.0;
        ui.horizontal(|ui| {
            let w = ui.available_width() - bw - 34.0;
            let r = field(ui, &mut st.adding, "Add something it must do", "Add something it must do", w);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (button(ui, "Add", false).clicked() || enter) && !st.adding.trim().is_empty() {
                if let Some(q) = app.projects.get_mut(p.id) {
                    let n = q.items.iter().map(|i| i.n).max().unwrap_or(0) + 1;
                    let at = q.items.iter().position(|i| i.full).unwrap_or(q.items.len());
                    q.items.insert(at, Item { n, text: std::mem::take(&mut st.adding).trim().to_string(), stage: q.stages.len() as u32, ..Default::default() });
                    q.settle_team();
                }
                if enter {
                    r.request_focus();
                }
            }
        });
    }
}

/// Who could fill a gap: someone who isn't on the team, a tester by role
/// for testing.
pub(crate) fn suggest(app: &App, p: &Project, test: bool) -> Option<u64> {
    let free = || app.agents.iter().filter(|a| !a.archived && a.provider.is_real() && a.id != p.chief && p.member(a.id).is_none());
    free().find(|a| guess_part(&a.role).1 == test).or_else(|| free().next()).map(|a| a.id)
}

/// One change to the team, made after the rows are drawn.
enum Edit {
    Add(Member),
    Off(u64),
    Builds(u64, bool),
    Tests(u64, bool),
}

fn plan_team(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project, gaps: &[(bool, String)]) {
    let chief = app.name_of(p.chief);
    let full = p.team.len() + 1 >= TEAM_MAX;
    let mut edit = None;
    crate::projects_board::hire_cards(ui, app, st, p);
    if p.hires.is_empty() {
        fit_rows(ui, app, p);
    }
    // a missing skill comes first: filling it may close the gap too
    for (_, words) in gaps.iter().filter(|_| p.hires.is_empty()) {
        let test = words.contains("test");
        needs_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui, words);
            ui.add_space(4.0);
            match suggest(app, p, test).filter(|_| !full) {
                Some(a) => {
                    if button(ui, &format!("Add {}", app.name_of(a)), true).clicked() {
                        edit = Some(Edit::Add(Member { agent: a, job: part_words(test).into(), builds: !test, tests: test, mine: true }));
                    }
                }
                None => soft(ui, if full { "The house is full. Take someone off first, or let someone else do it below." } else { "There's nobody else to add. Let someone on the team do it below, or make another agent on Home." }),
            }
        });
        ui.add_space(8.0);
    }
    team_row(ui, app, p.chief, "Runs the project. Hands out work, builds nothing.", |ui| {
        ui.label(rich("Chief of staff", 14.5, FOG()));
    });
    for m in &p.team {
        let name = app.name_of(m.agent);
        let pick = if m.mine { "Your pick".to_string() } else { format!("{chief}'s pick") };
        team_row(ui, app, m.agent, &format!("{}. {pick}. Runs on {}.", m.job.trim_end_matches('.'), app.runs_on(m.agent)), |ui| {
            if chip_box(ui, "Builds", m.builds, &name) {
                edit = Some(Edit::Builds(m.agent, !m.builds));
            }
            if chip_box(ui, "Tests", m.tests, &name) {
                edit = Some(Edit::Tests(m.agent, !m.tests));
            }
            if icon_button(ui, Icon::Cross, FOG(), 32.0, &format!("Take {name} off the team")).clicked() {
                edit = Some(Edit::Off(m.agent));
            }
        });
    }
    soft(ui, &format!("Whoever builds a line never tests it. Six fit in a house, {chief} included. They keep their own rooms at home, and what they learn here stays with this project."));
    ui.add_space(8.0);
    if little(ui, "Save this team for next time", "Save this team for next time").clicked() {
        st.text = format!("{} team", p.name);
        st.sheet = Sheet::SaveTeam;
    }
    let others: Vec<(u64, String)> = app.agents.iter().filter(|a| !a.archived && a.provider.is_real() && a.id != p.chief && p.member(a.id).is_none()).map(|a| (a.id, a.role.clone())).collect();
    if !others.is_empty() && !full {
        h2(ui, "Not on the team");
        for (a, role) in others {
            team_row(ui, app, a, &role, |ui| {
                if little(ui, "Add", &format!("Add {}", app.name_of(a))).clicked() {
                    edit = Some(Edit::Add(as_member(app, a, true)));
                }
            });
        }
    }
    if let (Some(e), Some(q)) = (edit, app.projects.get_mut(p.id)) {
        match e {
            Edit::Add(m) => q.team.push(m),
            Edit::Off(a) => q.team.retain(|m| m.agent != a),
            Edit::Builds(a, on) => q.team.iter_mut().filter(|m| m.agent == a).for_each(|m| m.builds = on),
            Edit::Tests(a, on) => q.team.iter_mut().filter(|m| m.agent == a).for_each(|m| m.tests = on),
        }
        q.settle_team();
    }
}

/// What doesn't suit the plan, each with one step and "Keep it".
fn fit_rows(ui: &mut Ui, app: &mut App, p: &Project) {
    for f in app.fits(p) {
        egui::Frame::none().fill(BG_DEEP()).rounding(10.0).inner_margin(egui::Margin::symmetric(16.0, 12.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui, &f.text);
            if matches!(f.fix, crate::project_fit::Fix::Model { .. }) {
                say(ui, rich("A new model counts everywhere this agent works, and may cost more.", 14.5, legible(FOG())));
            }
            ui.add_space(6.0);
            let name = app.name_of(f.agent);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                if let Some(w) = f.fix.word(app) {
                    if little(ui, &w, &format!("{w}: {name}")).clicked() {
                        app.mend_fit(p.id, &f);
                    }
                }
                if little(ui, "Keep it", &format!("Keep it: {}", f.text)).on_hover_text(format!("Leave {name} as it is. You won't be told again unless something changes.")).clicked() {
                    app.keep_fit(p.id, &f.key);
                }
            });
        });
        ui.add_space(8.0);
    }
}

fn chip_box(ui: &mut Ui, word: &str, on: bool, who: &str) -> bool {
    let ink = if on { on_accent() } else { FOG() };
    let g = ui.painter().layout_no_wrap(word.into(), bold(14.5), ink);
    let (r, resp) = ui.allocate_exact_size(g.size() + Vec2::new(20.0, 14.0), Sense::click());
    ui.painter().rect_filled(r, 9.0, if on { AMBER() } else { BG_CARD_HI() });
    ui.painter().galley(r.center() - g.size() / 2.0, g, ink);
    named(ui, &resp, egui::WidgetType::Checkbox, &format!("{who} {}", word.to_lowercase()), Some(on));
    resp.clicked()
}

/// Face, name and a line, with controls at the right (measured, so the
/// words take what's left).
fn team_row(ui: &mut Ui, app: &App, agent: u64, line: &str, right: impl FnOnce(&mut Ui)) {
    let key = egui::Id::new(("team_row", agent));
    let rw = ui.ctx().data(|d| d.get_temp::<f32>(key)).unwrap_or(150.0);
    let mut used = rw;
    row3(
        ui,
        rw,
        |ui| face_of(ui, app, agent, ts(38.0)),
        |ui| {
            say(ui, strong(&app.name_of(agent), 16.0, CREAM()));
            soft(ui, line);
        },
        |ui| {
            let r = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                right(ui);
            });
            used = r.response.rect.width();
        },
    );
    if (used - rw).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(key, used));
        ui.ctx().request_discard("a row's controls changed width");
    }
    hairline(ui);
}

/// How a line that can't have its command is marked.
pub(crate) const NEEDS_COMMANDS: &str = "needs a command, and you said no to those";

fn sentence_case(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// A few lines by their words, many by their number.
fn lines_named(p: &Project, ns: &[u32]) -> String {
    let words = |n: &u32| p.item(*n).map(|i| format!("\u{201c}{}\u{201d}", crate::truncate(i.text.trim_end_matches('.'), 60))).unwrap_or_default();
    match ns {
        [] => "no line yet".into(),
        _ if ns.len() >= p.counted() && ns.len() > 1 => "every line".into(),
        [a] => words(a),
        [a, b] => format!("{} and {}", words(a), words(b)),
        _ => format!("{} lines, such as {}", ns.len(), words(&ns[0])),
    }
}

/// The one choice about commands: who needs them, what yes means, and no
/// answer picked beforehand. On the plan, and later under Folder.
pub(crate) fn commands_choice(ui: &mut Ui, app: &mut App, p: &Project) {
    let cur = if p.commands { Some(true) } else { p.commands_said };
    if let Some(Some(yes)) = choose(ui, "Commands in this project's folder", cur, &[(Some(true), "Yes, allow commands"), (Some(false), "No commands")]) {
        if cur != Some(yes) {
            app.choose_commands(p.id, yes);
        }
    }
    ui.add_space(6.0);
    let who = p.commands_for();
    if who.is_empty() {
        body(ui, "Going by the plan, nobody needs to run commands.");
    }
    for (a, ns, cmds) in &who {
        body(ui, &format!("{} needs them for {}:", app.name_of(*a), lines_named(p, ns)));
        egui::Frame::none().fill(BG_DEEP()).rounding(8.0).inner_margin(egui::Margin::symmetric(12.0, 8.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for c in cmds.iter().take(6) {
                ui.add(egui::Label::new(RichText::new(c).font(mono(14.0)).color(CREAM())).wrap());
            }
        });
        ui.add_space(4.0);
    }
    ui.add_space(4.0);
    let small = |ui: &mut Ui, s: &str| say(ui, rich(s, 14.5, legible(FOG())));
    small(ui, "Yes means everyone on this team can start programs in this folder without asking each time, such as running what they made, testing it, or fetching building blocks from the internet. They're told to stay in this folder, but a command runs as you on this Mac and could reach further.");
    ui.add_space(4.0);
    small(ui, "It isn't a yes to paying, sending, publishing or handing over passwords. They're told to leave those to you, and risky steps in add-ons still ask.");
    ui.add_space(4.0);
    small(ui, "No means they only read and change files here. Lines that need a command are marked, and nobody asks you to allow one. You can change your choice later, under Folder.");
    let codex: Vec<String> = p.team.iter().filter(|m| app.agent_by_id(m.agent).is_some_and(|a| a.provider == crate::providers::Provider::Codex)).map(|m| app.name_of(m.agent)).collect();
    if !codex.is_empty() {
        ui.add_space(4.0);
        small(ui, &format!("{} on Codex. After a No, Rookery switches off Codex's own way to run commands, leaves out the add-ons in your Codex settings, and gives it Rookery's tools for reading files.", if codex.len() == 1 { format!("{} runs", codex[0]) } else { format!("{} run", crate::mail::names_list(&codex)) }));
    }
}

/// What the agents need, what Rookery saw when it tried, and what to do.
fn plan_tools(ui: &mut Ui, app: &mut App, p: &Project) {
    use crate::project_try::{Found, Need};
    // what's still to be decided comes first
    if p.commands_open() {
        needs_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            commands_part(ui, app, p);
        });
    }
    h2(ui, "What they need");
    soft(ui, "Rookery tries each of these itself, so nobody finds out halfway. No agent's word counts here.");
    ui.add_space(6.0);
    if p.trials.is_empty() {
        body(ui, "Nothing has been tried yet.");
    }
    let mut agents: Vec<u64> = Vec::new();
    for t in &p.trials {
        if !agents.contains(&t.agent) {
            agents.push(t.agent);
        }
    }
    // whoever is missing something first
    agents.sort_by_key(|a| !p.unmet().any(|t| t.agent == *a));
    for a in agents {
        ui.add_space(6.0);
        let name = if a == 0 { "Everyone".to_string() } else { app.name_of(a) };
        ui.horizontal(|ui| {
            if a != 0 {
                face_of(ui, app, a, ts(30.0));
            }
            ui.label(strong(&name, 16.0, CREAM()));
        });
        ui.add_space(2.0);
        for t in p.trials.iter().filter(|t| t.agent == a) {
            let (glyph, col) = match t.found {
                Found::Worked => (Shown::Proven, legible(LAUREL())),
                Found::Failed => (Shown::NotWorking, legible(CORAL())),
                Found::Person => (Shown::NeedsYou, legible(EMBER())),
                Found::Untried => (Shown::LeftOut, legible(FOG())),
                Found::Waiting | Found::Trying => (Shown::Testing, legible(BLUE())),
            };
            row3(
                ui,
                0.0,
                |ui| mark(ui, glyph),
                |ui| {
                    say(ui, strong(&if matches!(t.need, Need::Page { .. }) { t.need.words() } else { sentence_case(&t.need.words()) }, 15.5, CREAM()));
                    say(ui, rich(t.found.words(), 14.5, col));
                    if !t.found.open() && !t.why.is_empty() {
                        soft(ui, &t.why);
                    }
                    if matches!(t.found, Found::Failed | Found::Person | Found::Untried) {
                        soft(ui, &format!("It's for {}.", lines_named(p, &t.items)));
                        ui.add_space(4.0);
                        try_buttons(ui, app, p, t, &name);
                    }
                },
                |_| {},
            );
            ui.add_space(8.0);
        }
    }
    let unmet = p.unmet().count();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        if p.trying() && little(ui, "Skip what's left", "Skip what's still being tried").clicked() {
            app.skip_tries(p.id);
        }
        if unmet > 1 && !p.trying() && little(ui, "Try them all again", "Try everything that isn't there again").clicked() {
            app.try_again(p.id, None);
        }
    });
    ui.add_space(4.0);
    let cost = p.tries_cost();
    let asked = p.trials.iter().any(|t| t.need == Need::Engine && (t.usd > 0.0 || t.tokens > 0));
    soft(ui, &if asked { format!("These tries have cost {}, and that counts towards your limit.", guess_words(cost).trim_start_matches("about ")) } else { "These tries have cost nothing so far. An engine that hasn't answered yet is asked for one word.".into() });
    if unmet > 0 {
        ui.add_space(4.0);
        soft(ui, &format!("You can put these right and try again, ask {} for a plan that doesn't need them, or approve anyway.", app.name_of(p.chief)));
    }
    if !p.commands_open() {
        ui.add_space(14.0);
        commands_part(ui, app, p);
    }
}

fn commands_part(ui: &mut Ui, app: &mut App, p: &Project) {
    say(ui, strong("May they run commands in this project's folder?", 18.0, CREAM()));
    ui.add_space(4.0);
    commands_choice(ui, app, p);
}

/// The way on from something that isn't there.
pub(crate) fn try_buttons(ui: &mut Ui, app: &mut App, p: &Project, t: &crate::project_try::Trial, name: &str) {
    use crate::project_try::{Found, Need};
    let page = match &t.need {
        Need::Page { url, .. } => crate::engines::browser::host_of(url),
        _ => None,
    };
    if let (Some(host), Some(again)) = (&page, app.signing_in(t.id).map(|l| l.again)) {
        body(ui, &format!("Sign in to {host} in the window that opened. It's {name}'s own browser, and Rookery doesn't see what you type."));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            if again {
                ui.label(rich("Looking at the page again\u{2026}", 15.0, FOG()));
            } else if button(ui, "I've signed in", true).clicked() {
                app.signed_in_now(t.id);
            }
            if little(ui, "Show the window", &format!("Show {name}'s browser window")).clicked() && !crate::demo_only() && !cfg!(test) {
                app.show_browser_window(t.agent);
            }
            if little(ui, "Not now", &format!("Close {name}'s browser window")).clicked() {
                app.leave_sign_in();
            }
        });
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        let web = t.agent == 0 || app.agent_by_id(t.agent).is_some_and(|a| a.web);
        match (&t.need, &page) {
            (Need::Browser, _) if !web => {
                if little(ui, &format!("Give {name} a browser"), &format!("Give {name} a browser")).clicked() {
                    app.give_browser(p.id, t.agent);
                }
            }
            (Need::Page { .. }, _) if !web => {}
            (_, Some(host)) if t.found == Found::Person => {
                if little(ui, &format!("Open {host}"), &format!("Open {host} in {name}'s browser to sign in")).clicked() {
                    if let Err(e) = app.open_to_sign_in(p.id, t.id) {
                        app.note_for_you(e);
                    }
                }
            }
            _ => {
                if little(ui, "Try again", &format!("Try again: {name}, {}", t.need.words())).clicked() {
                    app.try_again(p.id, Some(t.id));
                }
            }
        }
    });
}

fn plan_yours(ui: &mut Ui, app: &App, p: &Project) {
    let chief = app.name_of(p.chief);
    body(ui, &if p.yours.is_empty() { format!("{chief} doesn't expect to need anything only you can do, but this always comes to you.") } else { format!("These are the things only you can do. {chief} asks when the work starts, with the exact steps, and the rest goes on meanwhile.") });
    ui.add_space(8.0);
    let line = |ui: &mut Ui, title: &str, why: &str| {
        row3(
            ui,
            0.0,
            |ui| mark(ui, Shown::NeedsYou),
            |ui| {
                say(ui, strong(title, 16.0, CREAM()));
                soft(ui, why);
            },
            |_| {},
        );
        ui.add_space(10.0);
    };
    for y in &p.yours {
        let mut why = y.why.trim().to_string();
        if !y.items.is_empty() {
            why.push_str(&format!(" Holds up {} of the {}.", p.behind(&y.items), p.items.len()));
        }
        if y.minutes > 0 {
            why.push_str(&format!(" About {}.", plural(y.minutes as usize, "minute", "minutes")));
        }
        line(ui, &y.title, why.trim());
    }
    line(ui, "Say yes to any change of plan", "A new goal, another agent or more money always comes to you first.");
    let judge = p.items.iter().filter(|i| i.judge).count();
    if judge > 0 {
        line(ui, &format!("Judge {}", plural(judge, "thing", "things")), "Only you can say whether it's right, so you're shown it when it's made.");
    }
}

fn plan_limits(ui: &mut Ui, app: &mut App, p: &Project) {
    let chief = app.name_of(p.chief);
    let g = app.project_guess(p);
    let (mut max, mut check, mut awake) = (p.max_usd, p.check, p.awake);
    let head = |ui: &mut Ui, s: &str| {
        ui.add_space(8.0);
        say(ui, strong(s, 16.0, CREAM()));
        ui.add_space(2.0);
    };
    head(ui, "Spend at most");
    dollars(ui, &mut max, 0.5);
    soft(ui, &format!("The work is likely to cost {}, going by what these agents usually cost. It stops before passing the limit and asks you.", guess_words(g)));
    if g.0 > max {
        say(ui, rich("That's more than the limit, so expect to be asked.", 14.5, EMBER()));
    }
    head(ui, &format!("How often {chief} checks in"));
    if let Some(c) = choose(ui, "Check in", check, &CHECKS) {
        check = c;
    }
    soft(ui, check_words(check));
    head(ui, "While they work");
    said_switch(ui, &mut awake, "Keep this Mac awake");
    soft(ui, "One agent works in the folder at a time, so nobody tests something half finished. Closing the lid still stops them; they carry on afterwards.");
    head(ui, "Folder");
    path_line(ui, &crate::project_files::show(&p.folder));
    if let Some(q) = app.projects.get_mut(p.id) {
        q.max_usd = max;
        q.check = check;
        q.awake = awake;
    }
}
