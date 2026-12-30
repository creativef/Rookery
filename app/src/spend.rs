// Rookery — what every run used, kept for the Usage page.
//
// Each finished run adds its tokens (and its price, when known) to one row
// per day, agent and model. Rows are small and grow by at most one per agent
// and model a day, so a year of use stays a few hundred kilobytes.
//
// Prices: Claude Code reports an API-price estimate for Claude models (a
// subscription isn't billed per token, so it's what the same work would cost
// on the API). OpenRouter publishes per-token prices, which Rookery applies.
// Models on this Mac cost nothing. Codex and providers without a price list
// count tokens only; the page says so.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::engines::Spend;
use crate::model::App;
use crate::providers::Provider;

/// Rows kept at most: about two years for ten agents.
const MAX_ROWS: usize = 20_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tally {
    pub runs: u32,
    pub input: u64,
    pub cached: u64,
    pub cache_write: u64,
    pub output: u64,
    /// Dollars, from the runs that had a price.
    pub cost: f64,
    /// Runs with no price (Codex, providers without a price list).
    pub unpriced: u32,
}

impl Tally {
    pub fn add(&mut self, o: &Tally) {
        self.runs += o.runs;
        self.input += o.input;
        self.cached += o.cached;
        self.cache_write += o.cache_write;
        self.output += o.output;
        self.cost += o.cost;
        self.unpriced += o.unpriced;
    }
    /// Tokens the model processed fresh: everything but cache reads.
    pub fn tokens(&self) -> u64 {
        self.input + self.cache_write + self.output
    }
    /// Every token, cache reads included.
    pub fn processed(&self) -> u64 {
        self.tokens() + self.cached
    }
    /// Share of the prompt that came from the cache.
    pub fn cache_hit(&self) -> Option<f64> {
        let prompt = self.input + self.cached + self.cache_write;
        (prompt > 0).then(|| self.cached as f64 / prompt as f64)
    }
    pub fn priced(&self) -> bool {
        self.runs > self.unpriced
    }
}

/// One day of one agent on one model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// Local calendar day, as days since 1970-01-01.
    pub day: i64,
    pub agent_id: u64,
    /// Kept so a deleted agent's history still has a name.
    pub agent: String,
    pub provider: String,
    pub model: String,
    #[serde(flatten)]
    pub t: Tally,
    /// Runs that used each skill, with what those runs used.
    #[serde(default)]
    pub skills: BTreeMap<String, Tally>,
}

// ------------------------------------------------------------------ dates

/// Days since 1970-01-01 for a calendar date (proleptic Gregorian).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// (year, month 1-12, day) for days since 1970-01-01.
pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn today() -> i64 {
    let t = crate::routines::local(crate::routines::now());
    days_from_civil(1900 + t.year as i64, t.mon as i64 + 1, t.mday as i64)
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "13 Dec"
pub fn short_day(day: i64) -> String {
    let (_, m, d) = civil_from_days(day);
    format!("{d} {}", MONTHS[(m - 1).clamp(0, 11) as usize])
}

/// "13 Dec 2026"
pub fn long_day(day: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    format!("{d} {} {y}", MONTHS[(m - 1).clamp(0, 11) as usize])
}

// ------------------------------------------------------------------ recording

impl App {
    /// Add one finished run to the books.
    /// Record one run's use; returns its price (None when unknown).
    pub fn record_spend(&mut self, i: usize, s: &Spend, skills: &[String]) -> Option<f64> {
        let day = if cfg!(test) && self.spend_day_override.is_some() { self.spend_day_override.unwrap() } else { today() };
        let (agent_id, agent, provider, endpoint, chosen) = {
            let a = &self.agents[i];
            (a.id, a.name.clone(), a.provider, a.endpoint, a.model.clone())
        };
        let model = if !s.model.trim().is_empty() {
            s.model.trim().to_string()
        } else if !chosen.trim().is_empty() {
            chosen.trim().trim_end_matches(":batch").to_string()
        } else {
            crate::providers::model_name(provider)
        };
        // OpenRouter's price list is fetched once a session (no key needed);
        // runs before it arrives are priced when it does (reprice_spend)
        if matches!(provider, Provider::OpenRouter | Provider::DeepSeek | Provider::Custom) {
            let _ = self.models_for(provider, endpoint);
        }
        let cost = match provider {
            Provider::Claude => s.cost_usd,
            Provider::Custom if self.custom(endpoint).is_some_and(|c| c.local) => Some(0.0),
            Provider::OpenRouter | Provider::DeepSeek | Provider::Custom => self.price_for(provider, endpoint, &model).map(|p| p.cost(s)),
            _ => None,
        };
        let t = Tally {
            runs: 1,
            input: s.input,
            cached: s.cached,
            cache_write: s.cache_write,
            output: s.output,
            cost: cost.unwrap_or(0.0),
            unpriced: cost.is_none() as u32,
        };
        let provider_name = self.provider_name(provider, endpoint);
        if self.spend_since.is_none() {
            self.spend_since = Some(day);
        }
        let pos = self.spend.iter().rposition(|r| r.day == day && r.agent_id == agent_id && r.model == model && r.provider == provider_name);
        let row = match pos {
            Some(p) => &mut self.spend[p],
            None => {
                self.spend.push(Row { day, agent_id, agent: agent.clone(), provider: provider_name, model, t: Tally::default(), skills: BTreeMap::new() });
                self.spend.last_mut().unwrap()
            }
        };
        row.agent = agent;
        row.t.add(&t);
        let mut seen: Vec<&String> = Vec::new();
        for sk in skills {
            if !seen.contains(&sk) {
                seen.push(sk);
                row.skills.entry(sk.clone()).or_default().add(&t);
            }
        }
        if self.spend.len() > MAX_ROWS {
            let extra = self.spend.len() - MAX_ROWS;
            self.spend.drain(..extra);
        }
        cost
    }
}

// ------------------------------------------------------------------ per job

/// What one job (one message to an agent, in a chat or a room) used.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct JobCost {
    /// The queue item.
    pub job: u64,
    pub agent_id: u64,
    pub room: Option<u64>,
    /// The answer it gave, once known (a message id in the chat or room).
    pub msg: Option<u64>,
    pub cost: f64,
    /// Some of it had no price (a model with no price list).
    pub unpriced: bool,
    pub tokens: u64,
    pub model: String,
    pub day: i64,
    /// For runs with no price of their own (Codex): what they come to at a
    /// known API price list. Not shown as a cost; used to keep limits.
    #[serde(default)]
    pub est: f64,
    /// Tokens of runs with no price and no known price list.
    #[serde(default)]
    pub unknown_tokens: u64,
}

/// Jobs remembered; the oldest go first.
pub const MAX_JOBS: usize = 5000;

/// "4.2k", "1.3M".
pub fn short_tokens(n: u64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1e6),
        n if n >= 1_000 => format!("{:.1}k", n as f64 / 1e3),
        n => n.to_string(),
    }
}

impl App {
    /// Add one run's use to its job (a job can take several turns).
    pub fn note_job_cost(&mut self, job: u64, agent_id: u64, room: Option<u64>, s: &Spend, cost: Option<f64>) {
        let used = s.input + s.cached + s.cache_write + s.output;
        let (est, unknown) = match cost {
            Some(_) => (0.0, 0),
            None => match self.known_price_estimate(agent_id, s) {
                Some(e) => (e, 0),
                None => (0.0, used),
            },
        };
        match self.job_costs.iter_mut().rev().find(|j| j.job == job && j.agent_id == agent_id) {
            Some(j) => {
                j.cost += cost.unwrap_or(0.0);
                j.unpriced |= cost.is_none();
                j.tokens += used;
                j.est += est;
                j.unknown_tokens += unknown;
            }
            None => {
                self.job_costs.push(JobCost { job, agent_id, room, msg: None, cost: cost.unwrap_or(0.0), unpriced: cost.is_none(), tokens: used, model: s.model.clone(), day: today(), est, unknown_tokens: unknown });
                if self.job_costs.len() > MAX_JOBS {
                    let extra = self.job_costs.len() - MAX_JOBS;
                    self.job_costs.drain(..extra);
                }
            }
        }
    }

    /// A run with no price of its own, at a known API price list (Codex at
    /// OpenAI's, as Plan savings does). None when no list knows the model.
    pub fn known_price_estimate(&self, agent_id: u64, s: &Spend) -> Option<f64> {
        let a = self.agent_by_id(agent_id)?;
        let model = if s.model.trim().is_empty() { a.model.trim().to_string() } else { s.model.trim().to_string() };
        match a.provider {
            Provider::Codex => {
                let (input, cached, output) = crate::savings::openai_price(&model)?;
                Some(((s.input + s.cache_write) as f64 * input + s.cached as f64 * cached + s.output as f64 * output) / 1_000_000.0)
            }
            Provider::Custom if self.custom(a.endpoint).is_some_and(|c| c.local) => Some(0.0),
            _ => None,
        }
    }

    /// The job ended: tie its cost to the answer it gave.
    pub fn tie_job_cost(&mut self, job: u64, agent_id: u64, msg: Option<u64>) {
        if let Some(j) = self.job_costs.iter_mut().rev().find(|j| j.job == job && j.agent_id == agent_id) {
            j.msg = msg;
        }
    }

    /// What an answer cost, for the line on hover.
    pub fn answer_cost(&self, msg: u64) -> Option<&JobCost> {
        self.job_costs.iter().rev().find(|j| j.msg == Some(msg))
    }

    /// Everything a room's jobs used: cost, tokens, jobs, and whether any was unpriced.
    pub fn room_cost(&self, room: u64) -> (f64, u64, usize, bool) {
        self.job_costs.iter().filter(|j| j.room == Some(room)).fold((0.0, 0, 0, false), |(c, t, n, u), j| (c + j.cost, t + j.tokens, n + 1, u || j.unpriced))
    }
}

/// "This answer: $0.012 · 4.2k tokens · claude-haiku".
pub fn cost_line(j: &JobCost) -> String {
    let price = if j.unpriced && j.cost == 0.0 { "price unknown".to_string() } else { money(j.cost) };
    let model = if j.model.is_empty() { String::new() } else { format!(" \u{b7} {}", j.model) };
    format!("This answer: {price} \u{b7} {} tokens{model}", short_tokens(j.tokens))
}

impl App {
    /// At start: fetch OpenRouter's price list if an agent uses it (a
    /// public list: no key, no Keychain), so its runs and limit are priced.
    pub fn want_prices(&mut self) {
        if self.agents.iter().any(|a| a.provider == Provider::OpenRouter) {
            let _ = self.models_for(Provider::OpenRouter, 0);
        }
    }

    /// Price the books' unpriced rows whose model now has a price (the list
    /// arrived after the runs). Prices are per token, so a row's total
    /// tokens give its exact cost.
    pub fn reprice_spend(&mut self) {
        for k in 0..self.spend.len() {
            if self.spend[k].t.unpriced == 0 {
                continue;
            }
            let Some(a) = self.agents.iter().find(|a| a.id == self.spend[k].agent_id) else { continue };
            if self.provider_name(a.provider, a.endpoint) != self.spend[k].provider {
                continue;
            }
            let Some(price) = self.price_for(a.provider, a.endpoint, &self.spend[k].model) else { continue };
            let cost = |t: &Tally| price.cost(&crate::engines::Spend { model: String::new(), input: t.input, cached: t.cached, cache_write: t.cache_write, output: t.output, cost_usd: None });
            let row = &mut self.spend[k];
            row.t.cost = cost(&row.t);
            row.t.unpriced = 0;
            for t in row.skills.values_mut() {
                t.cost = cost(t);
                t.unpriced = 0;
            }
        }
    }
}

// ------------------------------------------------------------------ reading

/// What the page asks: which agent (None for all) and which days.
#[derive(Clone, Copy)]
pub struct Filter {
    pub agent: Option<u64>,
    /// First day included; None for all time.
    pub from: Option<i64>,
}

impl Filter {
    pub fn keeps(&self, r: &Row) -> bool {
        self.agent.is_none_or(|a| a == r.agent_id) && self.from.is_none_or(|f| r.day >= f)
    }
}

pub fn total(rows: &[Row], f: Filter) -> Tally {
    let mut t = Tally::default();
    for r in rows.iter().filter(|r| f.keeps(r)) {
        t.add(&r.t);
    }
    t
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum By {
    Model,
    #[default]
    Agent,
    Provider,
    Day,
    Skill,
}

/// Totals grouped by `by`, biggest first (days newest first).
pub fn breakdown(rows: &[Row], f: Filter, by: By) -> Vec<(String, Tally)> {
    let mut groups: BTreeMap<String, (i64, Tally)> = BTreeMap::new();
    for r in rows.iter().filter(|r| f.keeps(r)) {
        match by {
            By::Skill => {
                for (k, t) in &r.skills {
                    groups.entry(k.clone()).or_default().1.add(t);
                }
            }
            _ => {
                let (key, order) = match by {
                    By::Model => (r.model.clone(), 0),
                    By::Agent => (r.agent_id.to_string(), 0),
                    By::Provider => (r.provider.clone(), 0),
                    _ => (long_day(r.day), r.day),
                };
                let g = groups.entry(key).or_default();
                g.0 = order;
                g.1.add(&r.t);
            }
        }
    }
    let mut v: Vec<(String, i64, Tally)> = groups.into_iter().map(|(k, (o, t))| (k, o, t)).collect();
    if by == By::Day {
        v.sort_by(|a, b| b.1.cmp(&a.1));
    } else {
        v.sort_by(|a, b| {
            b.2.cost
                .partial_cmp(&a.2.cost)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.2.tokens().cmp(&a.2.tokens()))
        });
    }
    if by == By::Agent {
        // show names, not ids: the newest name each agent had
        return v
            .into_iter()
            .map(|(id, _, t)| {
                let name = rows.iter().rev().find(|r| r.agent_id.to_string() == id).map(|r| r.agent.clone()).unwrap_or(id);
                (name, t)
            })
            .collect();
    }
    v.into_iter().map(|(k, _, t)| (k, t)).collect()
}

/// One value per day from `from` to `to`, for the chart.
pub fn daily(rows: &[Row], f: Filter, from: i64, to: i64) -> Vec<(i64, Tally)> {
    let mut v: Vec<(i64, Tally)> = (from..=to).map(|d| (d, Tally::default())).collect();
    for r in rows.iter().filter(|r| f.keeps(r) && r.day >= from && r.day <= to) {
        v[(r.day - from) as usize].1.add(&r.t);
    }
    v
}

/// "US$0.002", "US$1.24", "US$1,204"
pub fn money(x: f64) -> String {
    if x == 0.0 {
        return "US$0".into();
    }
    if x < 0.01 {
        // keep two significant digits for tiny sums
        let digits = (-x.log10()).ceil() as usize + 1;
        let s = format!("{:.*}", digits.min(8), x);
        let s = s.trim_end_matches('0').trim_end_matches('.');
        return format!("US${s}");
    }
    if x < 1000.0 {
        return format!("US${x:.2}");
    }
    let whole = x.round() as u64;
    let s = whole.to_string();
    let mut out = String::new();
    for (k, c) in s.chars().enumerate() {
        if k > 0 && (s.len() - k) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("US${out}")
}

/// "307", "23.28k", "1.4M"
pub fn count(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{:.2}k", n as f64 / 1000.0).replace(".00k", "k"),
        _ => format!("{:.2}M", n as f64 / 1_000_000.0).replace(".00M", "M"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn codex_runs_are_priced_from_the_known_list_and_unknown_models_count_tokens() {
        let mut a = crate::model::App::demo();
        a.agents[0].provider = crate::providers::Provider::Codex;
        a.agents[0].model = "gpt-6.1-terra".into();
        let id = a.agents[0].id;
        let s = crate::engines::Spend { model: String::new(), input: 1_000_000, cached: 0, cache_write: 0, output: 100_000, cost_usd: None };
        a.note_job_cost(1, id, None, &s, None);
        let j = a.job_costs.last().unwrap();
        assert!((j.est - 1.5).abs() < 1e-9 && j.cost == 0.0 && j.unknown_tokens == 0, "{j:?}");
        a.agents[0].model = "some-new-model".into();
        a.note_job_cost(2, id, None, &s, None);
        let j = a.job_costs.last().unwrap();
        assert_eq!((j.est, j.unknown_tokens), (0.0, 1_100_000));
    }

    use super::*;

    #[test]
    fn dates_round_trip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2026, 12, 13), 20_800);
        for d in [0, 59, 60, 20_800, 20_819, -1] {
            let (y, m, dd) = civil_from_days(d);
            assert_eq!(days_from_civil(y, m, dd), d);
        }
        assert_eq!(short_day(20_800), "13 Dec");
        assert_eq!(long_day(20_800), "13 Dec 2026");
    }

    #[test]
    fn money_and_counts_read_well() {
        assert_eq!(money(0.0023), "US$0.0023");
        assert_eq!(money(0.002), "US$0.002");
        assert_eq!(money(1.236), "US$1.24");
        assert_eq!(money(12_045.4), "US$12,045");
        assert_eq!(count(307), "307");
        assert_eq!(count(23_280), "23.28k");
        assert_eq!(count(1_400_000), "1.40M");
    }

    #[test]
    fn runs_add_up_by_day_agent_and_model() {
        let mut a = App::demo();
        a.spend.clear();
        a.agents[0].provider = Provider::Claude;
        a.agents[1].provider = Provider::Codex;
        a.spend_day_override = Some(20_800);
        let claude = Spend { model: "claude-opus-5-5".into(), input: 100, cached: 900, cache_write: 0, output: 50, cost_usd: Some(0.01) };
        a.record_spend(0, &claude, &["mug-pricing".into()]);
        a.record_spend(0, &claude, &[]);
        let codex = Spend { model: String::new(), input: 315, cached: 24_448, cache_write: 0, output: 1_247, cost_usd: None };
        a.record_spend(1, &codex, &[]);
        a.spend_day_override = Some(20_801);
        a.record_spend(0, &claude, &[]);
        assert_eq!(a.spend.len(), 3, "one row per day, agent and model");
        let all = total(&a.spend, Filter { agent: None, from: None });
        assert_eq!(all.runs, 4);
        assert_eq!(all.unpriced, 1);
        assert!((all.cost - 0.03).abs() < 1e-9);
        let one = total(&a.spend, Filter { agent: Some(a.agents[0].id), from: Some(20_801) });
        assert_eq!(one.runs, 1);
        assert_eq!(one.cache_hit(), Some(0.9));
        let by_agent = breakdown(&a.spend, Filter { agent: None, from: None }, By::Agent);
        assert_eq!(by_agent[0].0, a.agents[0].name, "most expensive first, by name");
        let skills = breakdown(&a.spend, Filter { agent: None, from: None }, By::Skill);
        assert_eq!(skills.len(), 1);
        assert_eq!((skills[0].0.as_str(), skills[0].1.runs), ("mug-pricing", 1));
        let days = daily(&a.spend, Filter { agent: None, from: None }, 20_799, 20_801);
        assert_eq!(days.iter().map(|d| d.1.runs).collect::<Vec<_>>(), [0, 3, 1]);
        // Codex rows fall back to the model the agent runs
        assert!(a.spend.iter().any(|r| r.agent_id == a.agents[1].id && !r.model.is_empty()));
    }

    #[test]
    fn openrouter_runs_are_priced_from_its_list() {
        let mut a = App::demo();
        a.spend.clear();
        a.agents[0].provider = Provider::OpenRouter;
        a.agents[0].model = "deepseek/flash".into();
        let s = Spend { model: "deepseek/flash".into(), input: 1_000_000, cached: 0, cache_write: 0, output: 1_000_000, cost_usd: Some(99.0) };
        a.record_spend(0, &s, &[]);
        assert_eq!(a.spend[0].t.unpriced, 1, "no price list loaded: unpriced, never Claude Code's guess");
        a.catalog.set_listing_for_test(
            crate::catalog::source(Provider::OpenRouter, 0),
            crate::catalog::parse_models(r#"{"data":[{"id":"deepseek/flash","name":"Flash","pricing":{"prompt":"0.0000002","completion":"0.0000008"}}]}"#).unwrap(),
        );
        a.record_spend(0, &s, &[]);
        assert!((a.spend[0].t.cost - 1.0).abs() < 1e-9, "{}", a.spend[0].t.cost);
    }

    #[test]
    fn each_answer_knows_what_it_cost_and_a_room_adds_its_answers_up() {
        let mut a = App::demo();
        let s = Spend { model: "claude-haiku".into(), input: 1000, cached: 3000, cache_write: 0, output: 200, cost_usd: Some(0.004) };
        let room = a.channels[0].id;
        a.note_job_cost(10, 1, None, &s, Some(0.004));
        a.note_job_cost(10, 1, None, &s, Some(0.002)); // a second turn of the same job
        a.tie_job_cost(10, 1, Some(500));
        let j = a.answer_cost(500).unwrap();
        assert!((j.cost - 0.006).abs() < 1e-9 && j.tokens == 8400);
        assert_eq!(cost_line(j), "This answer: US$0.006 \u{b7} 8.4k tokens \u{b7} claude-haiku");
        a.note_job_cost(11, 1, Some(room), &s, Some(0.01));
        a.note_job_cost(12, 2, Some(room), &s, None);
        let (c, t, n, unpriced) = a.room_cost(room);
        assert!((c - 0.01).abs() < 1e-9 && t == 8400 && n == 2 && unpriced);
        assert!(a.answer_cost(999).is_none());
    }
}
