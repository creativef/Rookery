// Rookery — daily spending limits.
//
// Each agent has a daily limit, and all agents together can have one too.
// Claude and OpenRouter report what a run costs, so their limit is in
// dollars (Claude's is Claude Code's API-price estimate). Codex, DeepSeek and
// custom providers count tokens only here, so their limit is in tokens:
// fresh tokens (input, cache writes, output), not cache reads. Rookery never
// invents a price. A day is the local calendar day.
//
// The gate sits in front of every run (your messages, routines, workflow
// steps, rooms, messages from other agents all start the same way). A run
// that crosses the limit finishes its turn; the next job is held, with a card
// in the agent's chat: Raise limit, Run once anyway, or Wait.

use serde::{Deserialize, Serialize};

use crate::model::{App, MsgKind, MsgPart, QueueState, SessionState, Speaker};
use crate::providers::Provider;

pub const DEFAULT_USD: f64 = 5.0;
pub const DEFAULT_TOKENS: u64 = 2_000_000;
/// A notice when an agent has used this share of its limit.
pub const WARN_AT: f64 = 0.8;
/// What a held workflow run shows while it waits.
pub const HELD: &str = "held: daily limit";

/// One agent's daily limit, and where it stands today.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    /// Dollars a day, for engines that report a price. None: unlimited.
    #[serde(default = "default_usd")]
    pub usd: Option<f64>,
    /// Fresh tokens a day, for engines that report tokens only. None: unlimited.
    #[serde(default = "default_tokens")]
    pub tokens: Option<u64>,
    /// The day its queue was held at the limit.
    #[serde(default)]
    pub held_day: Option<i64>,
    /// "Run once anyway": the next job may start over the limit.
    #[serde(default)]
    pub once: bool,
    /// The day the 80% notice went out.
    #[serde(default)]
    pub warned_day: Option<i64>,
}

fn default_usd() -> Option<f64> {
    Some(DEFAULT_USD)
}
fn default_tokens() -> Option<u64> {
    Some(DEFAULT_TOKENS)
}

impl Default for Limit {
    fn default() -> Self {
        Limit { usd: Some(DEFAULT_USD), tokens: Some(DEFAULT_TOKENS), held_day: None, once: false, warned_day: None }
    }
}

/// What a limit counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    Dollars,
    Tokens,
}

impl Measure {
    pub fn of(p: Provider) -> Measure {
        match p {
            Provider::Claude | Provider::OpenRouter => Measure::Dollars,
            _ => Measure::Tokens,
        }
    }
    /// "$5.00" or "2.0M tokens".
    pub fn show(self, v: f64) -> String {
        match self {
            Measure::Dollars => dollars(v),
            Measure::Tokens => format!("{} tokens", tokens(v)),
        }
    }
    /// Why this engine's limit is in tokens, for the person.
    pub fn why(self, p: Provider) -> &'static str {
        match (self, p) {
            (Measure::Dollars, Provider::Claude) => "Claude Code reports what each run would cost at API prices.",
            (Measure::Dollars, _) => "Rookery prices each run with OpenRouter's list of model prices.",
            (Measure::Tokens, Provider::OpenRouter) => "OpenRouter didn't give a price for this model, so this limit counts tokens.",
            (Measure::Tokens, Provider::Codex) => "Codex reports tokens, not dollars, so this limit counts tokens.",
            _ => "This provider reports tokens, not dollars here, so this limit counts tokens.",
        }
    }
}

/// "$5.00"; under ten cents, to the hundredth of a cent when it isn't a
/// whole cent, so $0.0098 never reads as "$0.01 of $0.01".
fn dollars(v: f64) -> String {
    let v = v.max(0.0) + 0.0;
    if v > 0.0 && v < 0.10 && ((v * 100.0) - (v * 100.0).round()).abs() > 0.005 {
        format!("${v:.4}")
    } else {
        format!("${v:.2}")
    }
}

/// "521k", "2.4M".
fn tokens(v: f64) -> String {
    let v = v.max(0.0);
    if v >= 1_000_000.0 {
        format!("{:.1}M", v / 1_000_000.0)
    } else if v >= 1_000.0 {
        format!("{:.0}k", v / 1_000.0)
    } else {
        format!("{v:.0}")
    }
}

/// Where an agent stands against its limit today.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    pub measure: Measure,
    pub used: f64,
    pub limit: Option<f64>,
}

impl Standing {
    pub fn share(&self) -> Option<f64> {
        self.limit.map(|l| if l <= 0.0 { 1.0 } else { self.used / l })
    }
    pub fn over(&self) -> bool {
        self.limit.is_some_and(|l| self.used >= l)
    }
}

/// The card's answer, kept with the card.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LimitCard {
    /// True when all agents together reached the overall limit.
    pub overall: bool,
    /// What the person chose ("Ran one more job", "Waiting until tomorrow").
    #[serde(default)]
    pub answered: Option<String>,
}

impl App {
    /// Today, as the spending books count days.
    pub fn cap_day(&self) -> i64 {
        if cfg!(test) {
            if let Some(d) = self.spend_day_override {
                return d;
            }
        }
        crate::spend::today()
    }

    /// How this agent's limit counts: OpenRouter in dollars only while
    /// OpenRouter lists a price for its model, else in tokens like Codex, so
    /// an unpriced model is still limited.
    pub fn measure_for(&self, i: usize) -> Measure {
        let a = &self.agents[i];
        match a.provider {
            Provider::OpenRouter if !self.has_price(i) => Measure::Tokens,
            p => Measure::of(p),
        }
    }

    /// Whether OpenRouter's list gives a price for this agent's model.
    pub fn has_price(&self, i: usize) -> bool {
        let a = &self.agents[i];
        self.price_for(a.provider, a.endpoint, &a.model).is_some()
    }

    /// What this agent used today, in its limit's measure.
    pub fn standing(&self, i: usize) -> Standing {
        let a = &self.agents[i];
        let day = self.cap_day();
        let measure = self.measure_for(i);
        let mut used = 0.0;
        for r in self.spend.iter().filter(|r| r.day == day && r.agent_id == a.id) {
            used += match measure {
                Measure::Dollars => r.t.cost,
                Measure::Tokens => r.t.tokens() as f64,
            };
        }
        let limit = match measure {
            Measure::Dollars => a.limit.usd,
            Measure::Tokens => a.limit.tokens.map(|t| t as f64),
        };
        Standing { measure, used, limit }
    }

    /// All agents' priced spend today, against the overall limit.
    pub fn overall_standing(&self) -> Standing {
        let day = self.cap_day();
        let used = self.spend.iter().filter(|r| r.day == day).map(|r| r.t.cost).sum();
        Standing { measure: Measure::Dollars, used, limit: self.overall_usd }
    }

    /// Why this agent may not start a job now, if it may not.
    pub fn over_limit(&self, i: usize) -> Option<(String, bool)> {
        let name = &self.agents[i].name;
        let s = self.standing(i);
        if s.over() {
            let l = s.measure.show(s.limit.unwrap_or(0.0));
            return Some((format!("{name} reached today's limit ({l}). Raise it, allow one more job, or wait until tomorrow."), false));
        }
        let o = self.overall_standing();
        if o.over() {
            let l = o.measure.show(o.limit.unwrap_or(0.0));
            return Some((format!("All agents together reached today's limit ({l}), so {name} is waiting. Raise it, allow one more job, or wait until tomorrow."), true));
        }
        None
    }

    pub fn is_held(&self, i: usize) -> bool {
        self.agents[i].limit.held_day.is_some()
    }

    /// The gate in front of every run. True: the job may start. False: it is
    /// held (the queue stays as it is) and the card is in the chat.
    pub fn cap_gate(&mut self, i: usize) -> bool {
        let Some((why, overall)) = self.over_limit(i) else {
            return true;
        };
        if self.agents[i].limit.once {
            self.agents[i].limit.once = false;
            return true;
        }
        let today = self.cap_day();
        // a job promoted to running but not started goes back in line
        let started = self.runs.contains_key(&self.agents[i].id);
        if !started {
            if let Some(q) = self.agents[i].queue.iter_mut().find(|q| q.state == QueueState::Running) {
                q.state = QueueState::Waiting;
            }
        }
        self.agents[i].session = SessionState::Paused;
        if self.agents[i].limit.held_day != Some(today) {
            self.agents[i].limit.held_day = Some(today);
            let id = self.push_engine_message(i, Speaker::System, MsgKind::Limit, why.clone());
            self.agents[i].parts.insert(id, MsgPart::Limit(LimitCard { overall, answered: None }));
            self.agents[i].unread += 1;
            let name = self.agents[i].name.clone();
            self.notice(crate::notify::Kind::Limit, Some(i), format!("{name} is held at its daily limit"), &why);
            self.mark_flows_held(self.agents[i].id, true);
        } else {
            // new work for an agent already held: say where it went, once
            let note = "Held at today's limit: this waits in the queue.";
            if self.agents[i].messages.last().map(|m| m.text.as_str()) != Some(note) {
                self.push_engine_message(i, Speaker::System, MsgKind::Note, note.to_string());
            }
            self.mark_flows_held(self.agents[i].id, true);
        }
        false
    }

    /// After a run's spend is booked: the 80% notice, once a day.
    pub fn after_spend(&mut self, i: usize) {
        let s = self.standing(i);
        let today = self.cap_day();
        let Some(share) = s.share() else { return };
        if share >= WARN_AT && !s.over() && self.agents[i].limit.warned_day != Some(today) {
            self.agents[i].limit.warned_day = Some(today);
            let name = self.agents[i].name.clone();
            let text = format!(
                "{name} has used {} of today's {} limit.",
                s.measure.show(s.used),
                s.measure.show(s.limit.unwrap_or(0.0))
            );
            self.push_engine_message(i, Speaker::System, MsgKind::Note, text.clone());
            self.notice(crate::notify::Kind::Limit, Some(i), format!("{name} is near its daily limit"), &text);
        }
    }

    /// Every frame: a new day lets held agents carry on.
    pub fn tick_caps(&mut self) {
        let today = self.cap_day();
        for i in 0..self.agents.len() {
            let Some(day) = self.agents[i].limit.held_day else { continue };
            if day >= today {
                continue;
            }
            self.release(i, "A new day: the daily limit has reset, so the queue carries on.");
        }
    }

    /// Let a held agent carry on (a new day, or a higher limit).
    fn release(&mut self, i: usize, note: &str) {
        self.agents[i].limit.held_day = None;
        self.agents[i].limit.once = false;
        for (_, p) in self.agents[i].parts.iter_mut() {
            if let MsgPart::Limit(c) = p {
                if c.answered.is_none() {
                    c.answered = Some("Limit reset".into());
                }
            }
        }
        if self.agents[i].queue.iter().any(|q| q.state != QueueState::Done) {
            self.agents[i].session = SessionState::Working;
        }
        self.push_engine_message(i, Speaker::System, MsgKind::Note, note.to_string());
        self.mark_flows_held(self.agents[i].id, false);
    }

    /// A limit was raised: anyone no longer over it carries on.
    pub fn limits_changed(&mut self) {
        for i in 0..self.agents.len() {
            if self.agents[i].limit.held_day.is_some() && self.over_limit(i).is_none() {
                self.release(i, "The limit was raised, so the queue carries on.");
            }
        }
    }

    /// The card's buttons.
    pub fn limit_once(&mut self, i: usize, msg: u64) {
        self.agents[i].limit.once = true;
        self.answer_limit(i, msg, "Ran one more job");
        self.agents[i].session = SessionState::Working;
    }

    pub fn limit_wait(&mut self, i: usize, msg: u64) {
        self.answer_limit(i, msg, "Waiting until tomorrow");
    }

    /// Raise limit: the agent's own limit in its edit sheet, or the overall
    /// one in Settings > General.
    pub fn limit_raise(&mut self, i: usize, msg: u64) {
        let overall = matches!(self.agents[i].parts.get(&msg), Some(MsgPart::Limit(c)) if c.overall);
        if overall {
            self.tab = crate::model::Tab_::Settings;
            self.settings_section = 0;
        } else {
            crate::creator::edit_instructions(self, i);
        }
    }

    fn answer_limit(&mut self, i: usize, msg: u64, what: &str) {
        if let Some(MsgPart::Limit(c)) = self.agents[i].parts.get_mut(&msg) {
            c.answered = Some(what.to_string());
        }
    }

    /// Workflow runs waiting on a held agent say so, and stop saying so once
    /// it carries on.
    fn mark_flows_held(&mut self, agent_id: u64, held: bool) {
        let name = self.agent_by_id(agent_id).map(|a| a.name.clone()).unwrap_or_default();
        for f in self.flows.iter_mut() {
            let Some(r) = f.runs.last_mut() else { continue };
            if !r.state.open() {
                continue;
            }
            let waits = r.steps.iter().any(|s| s.state == crate::flow::StepState::Running && s.job.is_some_and(|(a, _)| a == agent_id));
            if held && waits {
                r.result = format!("{HELD} ({name} reached today's limit; it carries on when the limit resets or is raised)");
            } else if !held && r.result.starts_with(HELD) {
                r.result.clear();
            }
        }
    }
}


// ------------------------------------------------------------------ screens

use egui::{Align, Layout, RichText, Vec2};

use crate::icons::Icon;
use crate::theme::*;
use crate::widgets::*;

/// "$0.42 of $5.00 today", or "$0.42 today, no limit".
pub fn today_line(s: &Standing) -> String {
    match s.limit {
        Some(l) if s.measure == Measure::Tokens => format!("{} of {} tokens today", tokens(s.used), tokens(l)),
        Some(l) => format!("{} of {} today", s.measure.show(s.used), s.measure.show(l)),
        None => format!("{} today, no limit", s.measure.show(s.used)),
    }
}

/// A thin bar: the engine's own calm colour, red only once over.
pub fn bar(ui: &mut egui::Ui, share: f64, calm: egui::Color32, w: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 6.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, R_BAR, tinted(FOG(), 40));
    let over = share >= 1.0;
    let mut f = r;
    f.set_width((r.width() * share.clamp(0.0, 1.0) as f32).max(if share > 0.0 { 3.0 } else { 0.0 }));
    p.rect_filled(f, R_BAR, if over { CORAL() } else { calm });
}

/// The side pane's "today" section: spend against the limit.
pub fn today_section(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let s = app.standing(idx);
    let provider = app.agents[idx].provider;
    let held = app.is_held(idx);
    section_label(ui, "today");
    let w = ui.available_width() - 8.0;
    bar(ui, s.share().unwrap_or(0.0), provider.tint(), w);
    ui.add_space(3.0);
    ui.horizontal_wrapped(|ui| {
        let tint = if s.over() { CORAL() } else { FOG() };
        ui.label(RichText::new(today_line(&s)).color(tint).size(ts(11.0)));
        help_dot(ui, s.measure.why(provider));
        ui.add_space(4.0);
        if link(ui, "Change").on_hover_text("Its daily limit, in Edit agent").clicked() {
            crate::creator::edit_instructions(app, idx);
        }
    });
    if held {
        ui.label(RichText::new("Held at the limit: the queue waits until tomorrow, or until you raise it.").color(CORAL()).size(ts(11.0)));
    }
}

/// The daily-limit row of the Create / Edit sheet: an amount in the
/// engine's own measure, or Unlimited.
pub fn limit_editor(ui: &mut egui::Ui, limit: &mut Limit, provider: Provider) {
    let measure = Measure::of(provider);
    limit_row(ui, limit, measure);
    if provider == Provider::OpenRouter {
        ui.add_space(4.0);
        ui.label(RichText::new("For a model OpenRouter lists no price for:").color(FOG()).size(ts(12.0)));
        limit_row(ui, limit, Measure::Tokens);
    }
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(
            RichText::new(format!("{} When it's reached, its queue waits and asks you; a turn already running finishes.", measure.why(provider)))
                .color(FOG())
                .size(ts(12.5)),
        )
        .wrap(),
    );
}

fn limit_row(ui: &mut egui::Ui, limit: &mut Limit, measure: Measure) {
    ui.push_id(measure == Measure::Tokens, |ui| ui.horizontal(|ui| {
        match measure {
            Measure::Dollars => {
                let mut unlimited = limit.usd.is_none();
                let mut v = limit.usd.unwrap_or(DEFAULT_USD);
                ui.add_enabled_ui(!unlimited, |ui| {
                    ui.add(egui::DragValue::new(&mut v).range(0.01..=1000.0).speed(0.05).fixed_decimals(2).prefix("$ ").suffix(" a day"));
                });
                ui.add_space(10.0);
                switch(ui, &mut unlimited, IRIS(), "Unlimited");
                ui.label(RichText::new("Unlimited").color(FOG()).size(ts(12.5)));
                limit.usd = if unlimited { None } else { Some(v) };
            }
            Measure::Tokens => {
                let mut unlimited = limit.tokens.is_none();
                let mut m = limit.tokens.unwrap_or(DEFAULT_TOKENS) as f64 / 1_000_000.0;
                ui.add_enabled_ui(!unlimited, |ui| {
                    ui.add(egui::DragValue::new(&mut m).range(0.01..=1000.0).speed(0.05).fixed_decimals(2).suffix(" M tokens a day"));
                });
                ui.add_space(10.0);
                switch(ui, &mut unlimited, IRIS(), "Unlimited");
                ui.label(RichText::new("Unlimited").color(FOG()).size(ts(12.5)));
                limit.tokens = if unlimited { None } else { Some((m * 1_000_000.0).round() as u64) };
            }
        }
    }));
}

/// The card in the chat when an agent reaches its limit.
pub fn limit_card(ui: &mut egui::Ui, app: &mut App, idx: usize, m: &crate::model::Message) {
    let card = match app.agents[idx].parts.get(&m.id) {
        Some(MsgPart::Limit(c)) => c.clone(),
        _ => return,
    };
    let open = card.answered.is_none();
    // a hold waits on the person: the ember card while it's open
    let tint = if open { EMBER() } else { FOG() };
    let frame = if open { crate::widgets::needs_frame() } else { egui::Frame::none().inner_margin(egui::Margin::symmetric(2.0, 6.0)) };
    frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                tile_at(ui, r, Icon::Gauge, tint);
                ui.label(RichText::new(if card.overall { "All agents reached today's limit" } else { "Daily limit reached" }).color(if open { EMBER() } else { FOG() }).size(ts(14.0)).family(strong_family()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(&m.time).color(DIM()).size(ts(10.5)));
                });
            });
            ui.add(egui::Label::new(RichText::new(&m.text).color(FOG()).size(ts(11.5))).wrap());
            ui.add_space(4.0);
            match &card.answered {
                None => {
                    ui.horizontal_wrapped(|ui| {
                        if action(ui, Icon::Gauge, "Raise limit", IRIS(), true).clicked() {
                            app.limit_raise(idx, m.id);
                        }
                        if action(ui, Icon::Play, "Run once anyway", AMBER(), true).on_hover_text("Lets exactly one more job start today").clicked() {
                            app.limit_once(idx, m.id);
                        }
                        if link(ui, "Wait").on_hover_text("The queue carries on tomorrow").clicked() {
                            app.limit_wait(idx, m.id);
                        }
                    });
                }
                Some(done) => {
                    ui.label(RichText::new(done).color(DIM()).size(ts(11.0)));
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{QueueItem, Tab_};

    fn app_with(provider: Provider) -> (App, usize) {
        let mut app = App::demo();
        app.spend_day_override = Some(20_000);
        app.spend.clear();
        let i = 0;
        app.agents[i].provider = provider;
        app.agents[i].limit = Limit::default();
        app.agents[i].session = SessionState::Working;
        app.agents[i].queue.clear();
        app.agents[i].queue.push(QueueItem { id: 901, text: "first".into(), state: QueueState::Waiting, added: "now".into(), ..Default::default() });
        app.agents[i].queue.push(QueueItem { id: 902, text: "second".into(), state: QueueState::Waiting, added: "now".into(), ..Default::default() });
        (app, i)
    }

    fn spend(app: &mut App, i: usize, usd: Option<f64>, tokens: u64) {
        let s = crate::engines::Spend { model: "m".into(), input: tokens, cached: 0, cache_write: 0, output: 0, cost_usd: usd };
        app.record_spend(i, &s, &[]);
        app.after_spend(i);
    }

    fn cards(app: &App, i: usize) -> usize {
        app.agents[i].messages.iter().filter(|m| m.kind == MsgKind::Limit).count()
    }

    fn openrouter_list(app: &mut App, model: &str, price: Option<crate::catalog::Price>) {
        let mut m = crate::catalog::ModelChoice { id: model.into(), label: model.into(), price: None };
        m.price = price;
        app.catalog.set_listing_for_test(crate::catalog::source(Provider::OpenRouter, 0), vec![m]);
    }

    #[test]
    fn an_openrouter_model_with_no_price_is_limited_in_tokens_and_says_so() {
        // OpenRouter runs recorded as "no price"
        let (mut app, i) = app_with(Provider::OpenRouter);
        app.agents[i].model = "m".into();
        openrouter_list(&mut app, "m", None);
        assert_eq!(app.measure_for(i), Measure::Tokens);
        assert!(Measure::Tokens.why(Provider::OpenRouter).contains("didn't give a price"));
        spend(&mut app, i, None, DEFAULT_TOKENS + 1);
        assert!(app.standing(i).over(), "{:?}", app.standing(i).used);
        assert!(!app.cap_gate(i), "the next job waits at the token limit");
    }

    #[test]
    fn openrouter_runs_are_priced_and_runs_from_before_the_price_list_are_priced_when_it_arrives() {
        let (mut app, i) = app_with(Provider::OpenRouter);
        app.agents[i].model = "m".into();
        // the list has not arrived: the run is kept unpriced, tokens counted
        spend(&mut app, i, None, 1_000_000);
        assert_eq!(app.spend[0].t.unpriced, 1);
        assert_eq!(app.measure_for(i), Measure::Tokens);
        // it arrives: $2 per million input tokens
        let p = crate::catalog::Price { input: 2e-6, output: 8e-6, cache_read: 2e-7, cache_write: 2e-6 };
        openrouter_list(&mut app, "m", Some(p));
        app.reprice_spend();
        assert_eq!(app.spend[0].t.unpriced, 0);
        assert!((app.spend[0].t.cost - 2.0).abs() < 1e-9, "{}", app.spend[0].t.cost);
        assert_eq!(app.measure_for(i), Measure::Dollars);
        assert!((app.standing(i).used - 2.0).abs() < 1e-9);
        // a later run is priced as it is recorded
        spend(&mut app, i, None, 1_000_000);
        assert!((app.standing(i).used - 4.0).abs() < 1e-9);
        // $5.00 a day: one more pushes it over
        spend(&mut app, i, None, 1_000_000);
        assert!(app.standing(i).over());
    }

    #[test]
    fn under_the_limit_a_job_may_start() {
        let (mut app, i) = app_with(Provider::Claude);
        spend(&mut app, i, Some(1.0), 10);
        assert!(app.cap_gate(i));
        assert_eq!(cards(&app, i), 0);
    }

    #[test]
    fn at_the_limit_the_next_job_is_held_with_one_card() {
        let (mut app, i) = app_with(Provider::Claude);
        app.agents[i].limit.usd = Some(0.01);
        // the first job ran and crossed the limit: its turn finished, the next waits
        spend(&mut app, i, Some(0.02), 10);
        app.agents[i].queue[0].state = QueueState::Done;
        app.agents[i].queue[1].state = QueueState::Running;
        assert!(!app.cap_gate(i));
        assert!(app.is_held(i));
        assert!(app.agents[i].session == SessionState::Paused);
        assert!(app.agents[i].queue[1].state == QueueState::Waiting, "the held job goes back in line, not lost");
        // asked again every frame: still one card
        assert!(!app.cap_gate(i));
        assert_eq!(cards(&app, i), 1);
        let card = app.agents[i].messages.iter().find(|m| m.kind == MsgKind::Limit).unwrap();
        assert!(card.text.contains("reached today's limit ($0.01)"), "{}", card.text);
    }

    #[test]
    fn a_held_agent_starts_no_run() {
        let (mut app, i) = app_with(Provider::Claude);
        app.agents[i].limit.usd = Some(0.01);
        spend(&mut app, i, Some(0.05), 10);
        app.start_next_run(i);
        assert!(app.runs.is_empty(), "nothing starts over the limit");
        assert!(app.is_held(i));
        assert!(app.agents[i].queue.iter().all(|q| q.state == QueueState::Waiting));
    }

    #[test]
    fn a_run_that_crosses_the_limit_finishes_its_turn_then_the_queue_holds() {
        use crate::engines::{EngineEvent as E, Run};
        let (mut app, i) = app_with(Provider::Claude);
        app.agents[i].limit.usd = Some(0.01);
        app.agents[i].queue[0].state = QueueState::Running;
        let id = app.agents[i].id;
        let s = crate::engines::Spend { model: "m".into(), input: 10, cached: 0, cache_write: 0, output: 5, cost_usd: Some(0.03) };
        // the spend arrives before the answer: the turn still finishes
        app.runs.insert(id, (Run::scripted(vec![E::Spend(s), E::Text("Here is the answer.".into()), E::Done]), 0));
        for _ in 0..4 {
            app.poll_engines();
        }
        assert!(app.agents[i].messages.iter().any(|m| m.text.contains("Here is the answer.")), "the turn that crossed the limit was not cut off");
        assert!(app.agents[i].queue.iter().find(|q| q.id == 901).unwrap().state == QueueState::Done);
        assert!(app.runs.is_empty(), "the second job did not start");
        assert!(app.is_held(i));
        assert!(app.agents[i].queue.iter().find(|q| q.id == 902).unwrap().state == QueueState::Waiting);
        assert_eq!(cards(&app, i), 1);
    }

    #[test]
    fn new_work_for_a_held_agent_waits_and_says_so_once() {
        let (mut app, i) = app_with(Provider::Claude);
        app.agents[i].limit.usd = Some(0.01);
        spend(&mut app, i, Some(0.05), 10);
        assert!(!app.cap_gate(i));
        for _ in 0..3 {
            app.agents[i].session = SessionState::Working;
            app.poll_engines();
        }
        assert!(app.runs.is_empty());
        let notes = app.agents[i].messages.iter().filter(|m| m.text.starts_with("Held at today's limit")).count();
        assert_eq!(notes, 1);
    }

    #[test]
    fn run_once_anyway_lets_exactly_one_job_through() {
        let (mut app, i) = app_with(Provider::Claude);
        app.agents[i].limit.usd = Some(0.01);
        spend(&mut app, i, Some(0.05), 10);
        assert!(!app.cap_gate(i));
        let msg = app.agents[i].messages.iter().find(|m| m.kind == MsgKind::Limit).unwrap().id;
        app.limit_once(i, msg);
        assert!(app.agents[i].session == SessionState::Working);
        assert!(app.cap_gate(i), "one more job may start");
        assert!(!app.cap_gate(i), "and only one");
        assert!(matches!(app.agents[i].parts.get(&msg), Some(MsgPart::Limit(c)) if c.answered.as_deref() == Some("Ran one more job")));
    }

    #[test]
    fn codex_is_limited_in_tokens_and_says_so() {
        let (mut app, i) = app_with(Provider::Codex);
        assert_eq!(app.standing(i).measure, Measure::Tokens);
        app.agents[i].limit.tokens = Some(1_000);
        spend(&mut app, i, None, 400);
        assert!(app.cap_gate(i), "400 of 1,000 tokens");
        spend(&mut app, i, None, 700);
        assert!(!app.cap_gate(i), "1,100 of 1,000 tokens");
        let card = app.agents[i].messages.iter().find(|m| m.kind == MsgKind::Limit).unwrap();
        assert!(card.text.contains("tokens"), "{}", card.text);
        assert!(Measure::Tokens.why(Provider::Codex).contains("Codex reports tokens, not dollars"));
        // a dollar limit means nothing to Codex: no price, so it can't trip it
        app.agents[i].limit.tokens = None;
        app.agents[i].limit.usd = Some(0.0);
        app.limits_changed();
        assert!(!app.is_held(i));
        assert!(app.cap_gate(i));
    }

    #[test]
    fn small_amounts_never_round_up_to_the_limit() {
        assert_eq!(Measure::Dollars.show(0.0098), "$0.0098");
        assert_eq!(Measure::Dollars.show(0.01), "$0.01");
        assert_eq!(Measure::Dollars.show(5.0), "$5.00");
        assert_eq!(Measure::Dollars.show(-0.0), "$0.00");
        assert_eq!(Measure::Tokens.show(521_000.0), "521k tokens");
    }

    #[test]
    fn unlimited_is_never_held() {
        let (mut app, i) = app_with(Provider::Claude);
        app.agents[i].limit.usd = None;
        spend(&mut app, i, Some(1_000.0), 10);
        assert!(app.cap_gate(i));
    }

    #[test]
    fn eighty_percent_sends_one_notice_a_day() {
        let (mut app, i) = app_with(Provider::Claude);
        app.focused = false;
        app.notices.only_away = false;
        app.banners.clear();
        spend(&mut app, i, Some(4.10), 10);
        spend(&mut app, i, Some(0.10), 10);
        let near = app.banners.iter().filter(|b| b.title.contains("near its daily limit")).count();
        assert_eq!(near, 1);
    }

    #[test]
    fn a_new_day_lets_a_held_agent_carry_on() {
        let (mut app, i) = app_with(Provider::Claude);
        app.agents[i].limit.usd = Some(0.01);
        spend(&mut app, i, Some(0.05), 10);
        assert!(!app.cap_gate(i));
        app.tick_caps();
        assert!(app.is_held(i), "same day: still held");
        app.spend_day_override = Some(20_001);
        app.tick_caps();
        assert!(!app.is_held(i));
        assert!(app.agents[i].session == SessionState::Working);
        assert!(app.agents[i].messages.last().unwrap().text.contains("new day"));
        assert!(app.cap_gate(i), "nothing spent yet today");
    }

    #[test]
    fn raising_the_limit_lets_it_carry_on() {
        let (mut app, i) = app_with(Provider::Claude);
        app.agents[i].limit.usd = Some(0.01);
        spend(&mut app, i, Some(0.05), 10);
        assert!(!app.cap_gate(i));
        app.agents[i].limit.usd = Some(1.0);
        app.limits_changed();
        assert!(!app.is_held(i));
        assert!(app.cap_gate(i));
    }

    #[test]
    fn the_overall_limit_holds_every_agent() {
        let (mut app, i) = app_with(Provider::Claude);
        let j = 1;
        app.agents[j].provider = Provider::Claude;
        app.agents[j].limit = Limit::default();
        app.overall_usd = Some(1.0);
        spend(&mut app, i, Some(0.6), 10);
        assert!(app.cap_gate(j));
        spend(&mut app, i, Some(0.6), 10);
        assert!(!app.cap_gate(j), "{} is under its own limit but all together are over", app.agents[j].name);
        let msg = app.agents[j].messages.iter().rev().find(|m| m.kind == MsgKind::Limit).unwrap().id;
        assert!(matches!(app.agents[j].parts.get(&msg), Some(MsgPart::Limit(c)) if c.overall));
        app.limit_raise(j, msg);
        assert!(app.tab == Tab_::Settings && app.settings_section == 0, "Raise limit opens Settings, General");
        app.overall_usd = None;
        app.limits_changed();
        assert!(app.cap_gate(j));
    }

    #[test]
    fn a_held_routine_says_so_instead_of_failing_quietly() {
        let (mut app, i) = app_with(Provider::Claude);
        app.agents[i].limit.usd = Some(0.01);
        spend(&mut app, i, Some(0.05), 10);
        let agent_id = app.agents[i].id;
        let mut r = crate::model::Routine::blank(4242, agent_id);
        r.name = "Morning check".into();
        r.task = "check".into();
        r.enabled = true;
        app.routines.push(r);
        app.run_routine(4242);
        let r = app.routines.iter().find(|r| r.id == 4242).unwrap();
        assert!(r.last_run.contains(HELD), "{}", r.last_run);
        assert!(app.agents[i].queue.iter().any(|q| q.text.contains("check")), "the job waits in the queue");
    }

    #[test]
    fn a_held_workflow_run_records_why() {
        let (mut app, i) = app_with(Provider::Claude);
        app.agents[i].limit.usd = Some(0.01);
        spend(&mut app, i, Some(0.05), 10);
        let agent_id = app.agents[i].id;
        app.flows.push(crate::flow::Flow::starter(777, "Digest", Some(agent_id)));
        let fi = app.flows.len() - 1;
        app.start_flow(fi, "go").unwrap();
        app.tick_flows();
        assert!(!app.cap_gate(i));
        let r = app.flows[fi].runs.last().unwrap();
        assert!(r.result.starts_with(HELD), "{}", r.result);
        app.spend_day_override = Some(20_001);
        app.tick_caps();
        assert!(app.flows[fi].runs.last().unwrap().result.is_empty(), "cleared once it carries on");
    }

    #[test]
    fn limits_and_the_held_day_are_saved() {
        let (mut app, i) = app_with(Provider::Claude);
        app.agents[i].limit.usd = Some(2.5);
        app.agents[i].limit.held_day = Some(20_000);
        app.overall_usd = Some(12.0);
        let json = crate::persist::snapshot_json(&app);
        let mut back = App::demo();
        crate::persist::apply_json(&mut back, &json);
        let a = back.agents.iter().find(|a| a.id == app.agents[i].id).unwrap();
        assert_eq!(a.limit.usd, Some(2.5));
        assert_eq!(a.limit.held_day, Some(20_000));
        assert_eq!(back.overall_usd, Some(12.0));
    }

    #[test]
    fn an_old_save_without_limits_gets_the_defaults() {
        let l: Limit = serde_json::from_str("{}").unwrap();
        assert_eq!(l.usd, Some(DEFAULT_USD));
        assert_eq!(l.tokens, Some(DEFAULT_TOKENS));
    }
}
