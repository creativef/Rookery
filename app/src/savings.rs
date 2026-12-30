//! Plan savings: what the runs on the Claude and ChatGPT plans would have
//! cost at API prices, this month, against what the plans cost.
//!
//! Claude Code reports each run's cost at API prices itself, so Claude's
//! figure is its own. Codex reports tokens only: they're priced from the
//! list below, and a model that isn't on it is said to have no known price
//! rather than guessed. Runs signed in with an API key were really paid at
//! those prices, so they saved nothing.

use std::collections::BTreeMap;

use crate::engines::auth::{AuthState, EngineKind};
use crate::model::App;
use crate::spend::{Row, Tally};

/// OpenAI's API prices per million tokens (input, cached input, output),
/// from public price lists in December 2026. Matched on the model's name.
pub const OPENAI_PRICES: &[(&str, f64, f64, f64)] = &[
    ("gpt-6.3-astra", 8.0, 0.40, 40.0),
    ("gpt-6.2-astra", 8.0, 0.40, 40.0),
    ("gpt-6.2-sol", 2.0, 0.20, 10.0),
    ("gpt-6.1-terra", 1.0, 0.05, 5.0),
    ("gpt-6-luna", 0.10, 0.01, 0.50),
];
pub const PRICES_AS_OF: &str = "December 2026";

/// The common plans, for the fee picker: (provider, name, dollars a month).
pub const PLANS: &[(&str, &str, f64)] = &[
    ("Claude", "Pro", 20.0),
    ("Claude", "Max 5x", 100.0),
    ("Claude", "Max 20x", 200.0),
    ("Codex", "Plus", 20.0),
    ("Codex", "Pro", 200.0),
];

pub fn openai_price(model: &str) -> Option<(f64, f64, f64)> {
    let m = model.trim().to_lowercase();
    OPENAI_PRICES.iter().find(|p| m == p.0 || m.starts_with(&format!("{}-", p.0))).map(|p| (p.1, p.2, p.3))
}

/// One plan's month.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlanMonth {
    pub runs: u32,
    /// What the priced runs would have cost at API prices.
    pub api_value: f64,
    /// Runs and tokens on models with no known price, by model.
    pub unknown: BTreeMap<String, (u32, u64)>,
}

/// The month's plan runs of one provider ("Claude" or "Codex"), from the
/// first of this month (`from`, as a day number) on.
pub fn month(rows: &[Row], provider: &str, from: i64) -> PlanMonth {
    let mut m = PlanMonth::default();
    for r in rows.iter().filter(|r| r.provider == provider && r.day >= from) {
        m.runs += r.t.runs;
        if provider == "Claude" {
            m.api_value += r.t.cost;
            if r.t.unpriced > 0 {
                let e = m.unknown.entry(r.model.clone()).or_default();
                e.0 += r.t.unpriced;
                e.1 += r.t.tokens();
            }
            continue;
        }
        match openai_price(&r.model) {
            Some(p) => m.api_value += cost(&r.t, p),
            None => {
                let e = m.unknown.entry(r.model.clone()).or_default();
                e.0 += r.t.runs;
                e.1 += r.t.processed();
            }
        }
    }
    m
}

fn cost(t: &Tally, (input, cached, output): (f64, f64, f64)) -> f64 {
    // Codex counts cache writes as ordinary input
    ((t.input + t.cache_write) as f64 * input + t.cached as f64 * cached + t.output as f64 * output) / 1_000_000.0
}

/// The first day of this month, as a day number.
pub fn month_start(today: i64) -> i64 {
    let (y, m, _) = crate::spend::civil_from_days(today);
    crate::spend::days_from_civil(y, m, 1)
}

/// How an engine is signed in: Some(true) on a plan, Some(false) with an
/// API key (paid at API prices), None when Rookery doesn't know yet.
pub fn on_plan(app: &App, kind: EngineKind) -> Option<bool> {
    match app.auth.get(&kind) {
        Some(AuthState::SignedIn(how)) => {
            let h = how.to_lowercase();
            if h.contains("api key") {
                Some(false)
            } else if h.contains("claude.ai") || h.contains("chatgpt") {
                Some(true)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The card on Usage.
pub fn card(ui: &mut egui::Ui, app: &mut App, width: f32) {
    use crate::theme::*;
    use egui::RichText;
    let today = crate::spend::today();
    let from = month_start(today);
    let plans: Vec<(&str, EngineKind, PlanMonth)> = [("Claude", EngineKind::Claude), ("Codex", EngineKind::Codex)]
        .into_iter()
        .map(|(p, k)| (p, k, month(&app.spend, p, from)))
        .filter(|(_, _, m)| m.runs > 0)
        .collect();
    if plans.is_empty() {
        return;
    }
    crate::theme::card_frame(BG_PANEL()).show(ui, |ui| {
        ui.set_width(width - 28.0);
        ui.label(RichText::new("Plan savings this month").color(CREAM()).size(ts(15.0)).family(strong_family()));
        ui.label(RichText::new("What your agents' runs on a Claude or ChatGPT plan would have cost at API prices, against what the plan costs.").color(FOG()).size(ts(12.0)));
        ui.add_space(8.0);
        for (provider, kind, m) in &plans {
            let plan_name = if *provider == "Claude" { "Claude plan" } else { "ChatGPT plan (Codex)" };
            let plan = on_plan(app, *kind);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(plan_name).color(CREAM()).size(ts(13.0)).strong());
                ui.label(RichText::new(format!("{} run{}", m.runs, if m.runs == 1 { "" } else { "s" })).color(DIM()).size(ts(12.0)));
            });
            if plan == Some(false) {
                ui.label(RichText::new(format!("Signed in with an API key: these runs were paid at API prices ({}), so there's nothing saved.", crate::spend::money(m.api_value))).color(FOG()).size(ts(12.0)));
                ui.add_space(8.0);
                continue;
            }
            let fee = app.plan_fees.get(*provider).copied();
            let line = match fee {
                _ if m.api_value == 0.0 && !m.unknown.is_empty() => "No API price is known for the models these runs used, so Rookery can't say what they'd have cost.".to_string(),
                Some(f) if f > 0.0 => {
                    let saved = m.api_value - f;
                    if saved >= 0.0 {
                        format!("{} at API prices, against {} for the plan: {} saved.", crate::spend::money(m.api_value), crate::spend::money(f), crate::spend::money(saved))
                    } else {
                        format!("{} at API prices, against {} for the plan: so far the plan costs {} more than the API would.", crate::spend::money(m.api_value), crate::spend::money(f), crate::spend::money(-saved))
                    }
                }
                _ => format!("{} at API prices. Pick your plan below to see what you saved.", crate::spend::money(m.api_value)),
            };
            ui.label(RichText::new(line).color(if fee.is_some_and(|f| m.api_value >= f) { legible(LAUREL()) } else { CREAM() }).size(ts(13.0)));
            if plan.is_none() {
                ui.label(RichText::new("Rookery hasn't checked how this engine is signed in yet; the figure assumes a plan.").color(DIM()).size(ts(11.5)));
            }
            for (model, (runs, tokens)) in &m.unknown {
                ui.label(
                    RichText::new(format!("{runs} run{} on {} ({} tokens) not counted: no API price known for it.", if *runs == 1 { "" } else { "s" }, if model.is_empty() { "the default model" } else { model }, crate::spend::short_tokens(*tokens)))
                        .color(DIM())
                        .size(ts(11.5)),
                );
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Your plan").color(DIM()).size(ts(12.0)));
                for (p, name, dollars) in PLANS.iter().filter(|p| p.0 == *provider) {
                    let on = fee == Some(*dollars) && app.plan_fees.contains_key(*p);
                    if crate::widgets::chip_click(ui, None, &format!("{name} ${dollars:.0}"), AMBER(), on) {
                        if on {
                            app.plan_fees.remove(*p);
                        } else {
                            app.plan_fees.insert(p.to_string(), *dollars);
                        }
                    }
                }
            });
            ui.add_space(8.0);
        }
        let codex = plans.iter().any(|p| p.0 == "Codex");
        ui.label(
            RichText::new(if codex {
                format!("Claude's figure is what Claude Code reports for each run. Codex runs are priced from OpenAI's public API prices as of {PRICES_AS_OF}.")
            } else {
                "The figure is what Claude Code reports for each run at API prices.".to_string()
            })
            .color(DIM())
            .size(ts(11.0)),
        );
    });
    ui.add_space(14.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(provider: &str, model: &str, day: i64, t: Tally) -> Row {
        Row { day, agent_id: 1, agent: "A".into(), provider: provider.into(), model: model.into(), t, skills: Default::default() }
    }

    #[test]
    fn codex_runs_are_priced_from_the_list_and_unknown_models_are_said_not_guessed() {
        let t = Tally { runs: 2, input: 1_000_000, cached: 2_000_000, cache_write: 0, output: 100_000, cost: 0.0, unpriced: 2 };
        let rows = vec![
            row("Codex", "gpt-6.1-terra", 100, t.clone()),
            row("Codex", "gpt-5.5", 100, t.clone()),
            row("Codex", "gpt-6.1-terra", 90, t.clone()),
            row("OpenRouter", "x", 100, t.clone()),
        ];
        let m = month(&rows, "Codex", 95);
        assert_eq!(m.runs, 4);
        // 1M input $1 + 2M cached $0.10 + 0.1M output $0.50
        assert!((m.api_value - 1.60).abs() < 1e-9, "{}", m.api_value);
        assert_eq!(m.unknown.get("gpt-5.5"), Some(&(2, 3_100_000)));
        assert_eq!(openai_price("GPT-6.3-Astra-2026-12-11"), Some((8.0, 0.40, 40.0)));
        assert_eq!(openai_price("gpt-6.3"), None);
    }

    #[test]
    fn claude_uses_what_claude_code_reported_and_the_month_starts_on_the_first() {
        let t = Tally { runs: 3, cost: 4.25, ..Default::default() };
        let rows = vec![row("Claude", "claude-opus-5-5", 200, t.clone()), row("Claude", "claude-opus-5-5", 150, t)];
        let start = month_start(200);
        let (_, _, d) = crate::spend::civil_from_days(start);
        assert_eq!(d, 1);
        let m = month(&rows, "Claude", start.max(151));
        assert_eq!((m.runs, m.api_value), (3, 4.25));
    }

    #[test]
    fn an_api_key_sign_in_saves_nothing_and_a_plan_does() {
        let mut app = App::demo();
        app.auth.insert(EngineKind::Claude, AuthState::SignedIn("Console API key".into()));
        app.auth.insert(EngineKind::Codex, AuthState::SignedIn("ChatGPT \u{b7} d@example.com".into()));
        assert_eq!(on_plan(&app, EngineKind::Claude), Some(false));
        assert_eq!(on_plan(&app, EngineKind::Codex), Some(true));
        app.auth.insert(EngineKind::Claude, AuthState::SignedIn("claude.ai account \u{b7} d@example.com".into()));
        assert_eq!(on_plan(&app, EngineKind::Claude), Some(true));
        app.auth.remove(&EngineKind::Codex);
        assert_eq!(on_plan(&app, EngineKind::Codex), None);
    }
}
