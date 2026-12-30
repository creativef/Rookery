// Rookery — the Usage dashboard: what your agents used, for all of them or
// one at a time.
//
// Every chart is drawn from the first day, empty or not: ghost bars, a grey
// ring and a blank activity grid show where the numbers will land, and they
// fill in as agents run. Live numbers that exist from the start (turns,
// context in use) fill the agent cards straight away.

use egui::{Align, Align2, Color32, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};

use crate::model::App;
use crate::spend::{self, By, Filter, Tally};
use crate::theme::*;
use crate::widgets::*;

pub struct UsageUi {
    /// None: all agents.
    pub agent: Option<u64>,
    /// 7, 30 or 90; 0 for all time.
    pub days: u32,
    pub tokens: bool,
    pub by: By,
    /// What the ring splits by: provider (false) or agent (true).
    pub ring_by_agent: bool,
}

impl Default for UsageUi {
    fn default() -> Self {
        UsageUi { agent: None, days: 30, tokens: false, by: By::Model, ring_by_agent: true }
    }
}

pub fn screen(ui: &mut egui::Ui, app: &mut App) {
    egui::ScrollArea::vertical().drag_to_scroll(false).id_salt("usage").auto_shrink([false, false]).show(ui, |ui| { crate::widgets::follow_focus(ui);
        ui.add_space(4.0);
        page(ui, app);
        ui.add_space(24.0);
    });
}

// ------------------------------------------------------------------ colours

fn provider_tint(name: &str) -> Color32 {
    match name {
        "Claude" => CLAY(),
        "Codex" => BLUE(),
        "OpenRouter" => IRIS(),
        "DeepSeek" => LAUREL(),
        _ => AMBER(),
    }
}

/// A steady colour for a slice that isn't a provider.
fn slice_tint(k: usize) -> Color32 {
    let set = [AMBER(), IRIS(), LAUREL(), CLAY(), BLUE()];
    set[k % set.len()]
}

fn faint(c: Color32, a: u8) -> Color32 {
    rgba(c.r(), c.g(), c.b(), a)
}

// ------------------------------------------------------------------ data

struct AgentRow {
    id: u64,
    name: String,
    role: String,
    seed: u64,
    palette: usize,
    tint: Color32,
    engine: String,
    turns: u32,
    compacted: u32,
    used: u32,
    window: u32,
    memories: usize,
    deleted: bool,
}

fn agent_rows(app: &App) -> Vec<AgentRow> {
    let mut v: Vec<AgentRow> = app
        .agents
        .iter()
        .filter(|a| !a.archived && (a.provider.is_real() || a.turns > 0 || app.spend.iter().any(|r| r.agent_id == a.id)))
        .map(|a| AgentRow {
            id: a.id,
            name: a.name.clone(),
            role: crate::widgets::md_plain(&a.role),
            seed: a.seed,
            palette: a.palette,
            tint: a.tint(),
            engine: format!("{} \u{00b7} {}", app.provider_name(a.provider, a.endpoint), app.model_label(a.provider, &a.model)),
            turns: a.turns,
            compacted: a.compacted,
            used: a.context_used,
            window: a.window(),
            memories: a.memories.len(),
            deleted: false,
        })
        .collect();
    for r in app.spend.iter().rev() {
        if !v.iter().any(|x| x.id == r.agent_id) {
            v.push(AgentRow {
                id: r.agent_id,
                name: r.agent.clone(),
                role: "Deleted agent".into(),
                seed: r.agent_id,
                palette: 0,
                tint: DIM(),
                engine: r.provider.clone(),
                turns: 0,
                compacted: 0,
                used: 0,
                window: 1,
                memories: 0,
                deleted: true,
            });
        }
    }
    v
}

fn value(t: &Tally, money: bool) -> f64 {
    if money { t.cost } else { t.tokens() as f64 }
}

fn show(v: f64, money: bool) -> String {
    if money { spend::money(v) } else { spend::count(v.round() as u64) }
}

/// Per day and per provider, for the stacked chart.
fn daily_by_provider(app: &App, f: Filter, from: i64, to: i64) -> (Vec<String>, Vec<Vec<Tally>>) {
    let mut names: Vec<String> = Vec::new();
    for r in app.spend.iter().filter(|r| f.keeps(r) && r.day >= from && r.day <= to) {
        if !names.contains(&r.provider) {
            names.push(r.provider.clone());
        }
    }
    let mut days: Vec<Vec<Tally>> = (from..=to).map(|_| vec![Tally::default(); names.len()]).collect();
    for r in app.spend.iter().filter(|r| f.keeps(r) && r.day >= from && r.day <= to) {
        let p = names.iter().position(|n| *n == r.provider).unwrap();
        days[(r.day - from) as usize][p].add(&r.t);
    }
    (names, days)
}

// ------------------------------------------------------------------ the page

fn page(ui: &mut egui::Ui, app: &mut App) {
    let agents = agent_rows(app);
    if let Some(a) = app.usage_ui.agent {
        if !agents.iter().any(|x| x.id == a) {
            app.usage_ui.agent = None;
        }
    }
    today_block(ui, app, &agents);
    ui.add_space(28.0);
    header(ui, app, &agents);
    ui.add_space(16.0);
    // nothing has ever run: what will be here, instead of a wall of zeros
    if app.spend.is_empty() {
        crate::teach::usage(ui, app);
        return;
    }

    let today = spend::today();
    let days = if app.usage_ui.days > 0 { app.usage_ui.days as i64 } else { (today - app.spend_since.unwrap_or(today) + 1).clamp(14, 366) };
    let from = today - days + 1;
    let f = Filter { agent: app.usage_ui.agent, from: (app.usage_ui.days > 0).then_some(from) };
    let prev = Filter { agent: app.usage_ui.agent, from: Some(from - days) };
    let t = spend::total(&app.spend, f);
    let before = {
        let all = spend::total(&app.spend, prev);
        let mut b = all.clone();
        // only the span just before this one
        b.runs -= t.runs.min(b.runs);
        b.cost -= t.cost.min(b.cost);
        b.input -= t.input.min(b.input);
        b.cached -= t.cached.min(b.cached);
        b.cache_write -= t.cache_write.min(b.cache_write);
        b.output -= t.output.min(b.output);
        b
    };
    let money = !app.usage_ui.tokens;
    let series = spend::daily(&app.spend, f, from, today);
    let empty = t.runs == 0;
    let chosen: Vec<&AgentRow> = agents.iter().filter(|a| app.usage_ui.agent.is_none_or(|id| id == a.id)).collect();
    let turns: u32 = chosen.iter().map(|a| a.turns).sum();

    // keep clear of the scroll bar
    let w = ui.available_width() - 10.0;
    let gap = 14.0;
    let wide = w > 980.0;

    // ---- one agent: its own card on top
    if let Some(a) = chosen.first().filter(|_| app.usage_ui.agent.is_some()) {
        agent_hero(ui, a, &t, money);
        ui.add_space(gap);
    }

    // ---- four headline tiles with their trend
    let cols = if wide { 4 } else { 2 };
    let tile_w = (w - gap * (cols as f32 - 1.0)) / cols as f32;
    let spark = |pick: &dyn Fn(&Tally) -> f64| series.iter().map(|(_, t)| pick(t)).collect::<Vec<f64>>();
    let turn_bars: Vec<(f64, Color32)> = chosen.iter().map(|a| (a.turns as f64, a.tint)).collect();
    let tiles: Vec<(String, String, String, Vec<f64>, Color32, Option<f64>)> = vec![
        (
            if money { "Spend".into() } else { "Tokens".into() },
            show(value(&t, money), money),
            delta(value(&t, money), value(&before, money)),
            spark(&|t| value(t, money)),
            AMBER(),
            None,
        ),
        ("Runs".into(), t.runs.to_string(), delta(t.runs as f64, before.runs as f64), spark(&|t| t.runs as f64), IRIS(), None),
        (
            "Cache hit rate".into(),
            t.cache_hit().map(|h| format!("{:.0}%", h * 100.0)).unwrap_or_else(|| "0%".into()),
            "of prompt tokens came from the cache".into(),
            Vec::new(),
            LAUREL(),
            Some(t.cache_hit().unwrap_or(0.0)),
        ),
        (
            "Turns".into(),
            turns.to_string(),
            format!("across {} agent{}", chosen.len(), if chosen.len() == 1 { "" } else { "s" }),
            Vec::new(),
            BLUE(),
            None,
        ),
    ];
    for row in tiles.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (label, big, sub, line, tint, ring) in row {
                let bars = (label == "Turns").then_some(turn_bars.as_slice());
                kpi(ui, tile_w, label, big, sub, line, *tint, *ring, bars);
            }
        });
        ui.add_space(gap);
    }

    // ---- what the plans saved, this month
    if app.usage_ui.agent.is_none() {
        crate::savings::card(ui, app, w);
    }

    // ---- daily chart + where it went
    let (names, stacks) = daily_by_provider(app, f, from, today);
    let ring_groups: Vec<(String, Tally, Color32)> = if app.usage_ui.ring_by_agent && app.usage_ui.agent.is_none() {
        spend::breakdown(&app.spend, f, By::Agent)
            .into_iter()
            .map(|(n, t)| {
                let c = agents.iter().find(|a| a.name == n).map(|a| a.tint).unwrap_or(DIM());
                (n, t, c)
            })
            .collect()
    } else if app.usage_ui.agent.is_some() {
        spend::breakdown(&app.spend, f, By::Model).into_iter().enumerate().map(|(k, (n, t))| (n, t, slice_tint(k))).collect()
    } else {
        spend::breakdown(&app.spend, f, By::Provider).into_iter().map(|(n, t)| {
            let c = provider_tint(&n);
            (n, t, c)
        }).collect()
    };
    // the daily limit, drawn across the chart in the measure it counts
    let limit_line: Option<(f64, String)> = match app.usage_ui.agent {
        Some(id) => app.agents.iter().position(|a| a.id == id).and_then(|i| {
            let s = app.standing(i);
            let fits = (s.measure == crate::cap::Measure::Dollars) == money;
            s.limit.filter(|_| fits).map(|l| (l, format!("{}'s limit", app.agents[i].name)))
        }),
        None if money => app.overall_usd.map(|l| (l, "All agents' limit".to_string())),
        None => None,
    };
    let chart_card = |ui: &mut egui::Ui, width: f32| {
        card_h(ui, width, 330.0, |ui| {
            ui.horizontal(|ui| {
                title(ui, if money { "Daily spend" } else { "Daily tokens" });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some((l, who)) = &limit_line {
                        ui.label(RichText::new(format!("{who} {}", show(*l, money))).color(FOG()).size(ts(11.5)));
                        ui.add_space(10.0);
                    }
                    for (k, n) in names.iter().enumerate().rev() {
                        let has = stacks.iter().any(|d| value(&d[k], money) > 0.0);
                        if has {
                            legend(ui, n, provider_tint(n));
                        }
                    }
                });
            });
            ui.add_space(8.0);
            stacked_chart(ui, from, &stacks, &names, money, 250.0, empty, limit_line.clone());
        });
    };
    let mut ring_by_agent = app.usage_ui.ring_by_agent;
    let one = app.usage_ui.agent.is_some();
    let ring_card = |ui: &mut egui::Ui, width: f32, ring_by_agent: &mut bool| {
        card_h(ui, width, 330.0, |ui| {
            // the title and its two toggles: one line when they fit, two when not
            let toggles = |ui: &mut egui::Ui, ring_by_agent: &mut bool| {
                if small_toggle(ui, "Providers", !*ring_by_agent) {
                    *ring_by_agent = false;
                }
                if small_toggle(ui, "Agents", *ring_by_agent) {
                    *ring_by_agent = true;
                }
            };
            let need = crate::widgets::text_width(ui, "Where it went", ts(15.0)) + crate::widgets::text_width(ui, "Providers Agents", ts(11.5)) + 50.0;
            if one || need <= ui.available_width() {
                ui.horizontal(|ui| {
                    title(ui, if one { "By model" } else { "Where it went" });
                    if !one {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| toggles(ui, ring_by_agent));
                    }
                });
            } else {
                title(ui, "Where it went");
                ui.horizontal(|ui| toggles(ui, ring_by_agent));
            }
            ui.add_space(24.0);
            donut(ui, &ring_groups, &t, money);
        });
    };
    if wide {
        let right = (w * 0.34).clamp(320.0, 440.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            chart_card(ui, w - right - gap);
            ring_card(ui, right, &mut ring_by_agent);
        });
    } else {
        chart_card(ui, w);
        ui.add_space(gap);
        ring_card(ui, w, &mut ring_by_agent);
    }
    app.usage_ui.ring_by_agent = ring_by_agent;
    ui.add_space(gap);

    // ---- token mix + activity
    let mix_card = |ui: &mut egui::Ui, width: f32| {
        card_h(ui, width, 340.0, |ui| {
            title(ui, "Token mix");
            ui.label(RichText::new("What the models read and wrote. Cache reads are the cheap part.").color(DIM()).size(ts(11.5)));
            ui.add_space(12.0);
            token_mix(ui, &t);
        });
    };
    let heat_card = |ui: &mut egui::Ui, width: f32| {
        card_h(ui, width, 340.0, |ui| {
            title(ui, "Activity");
            ui.label(RichText::new("Runs per day over the last 12 weeks. The stronger the colour, the more runs.").color(DIM()).size(ts(11.5)));
            ui.add_space(12.0);
            heatmap(ui, app, Filter { agent: app.usage_ui.agent, from: None }, today);
        });
    };
    if wide {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            mix_card(ui, (w - gap) / 2.0);
            heat_card(ui, (w - gap) / 2.0);
        });
    } else {
        mix_card(ui, w);
        ui.add_space(gap);
        heat_card(ui, w);
    }
    ui.add_space(gap);

    // ---- the agents, each with its share and its context ring
    if !one {
        card(ui, w, |ui| {
            ui.horizontal(|ui| {
                title(ui, "Agents");
                ui.label(RichText::new("Click one to see only that agent.").color(DIM()).size(ts(11.5)));
            });
            ui.add_space(8.0);
            let by_agent = spend::breakdown(&app.spend, f, By::Agent);
            let top = by_agent.iter().map(|(_, t)| value(t, money)).fold(0.0, f64::max);
            let max_turns = agents.iter().map(|a| a.turns).max().unwrap_or(0).max(1);
            let mut pick: Option<u64> = None;
            let mut order: Vec<&AgentRow> = agents.iter().collect();
            let val = |a: &AgentRow| by_agent.iter().find(|(n, _)| *n == a.name).map(|(_, t)| value(t, money)).unwrap_or(0.0);
            order.sort_by(|a, b| val(b).partial_cmp(&val(a)).unwrap_or(std::cmp::Ordering::Equal).then(b.turns.cmp(&a.turns)));
            for a in order {
                let mine = by_agent.iter().find(|(n, _)| *n == a.name).map(|(_, t)| t.clone()).unwrap_or_default();
                let today = app.agents.iter().position(|x| x.id == a.id && x.provider.is_real()).map(|i| {
                    let s = app.standing(i);
                    let line = match s.limit {
                        Some(l) if s.over() => format!("at limit today ({})", s.measure.show(l)),
                        Some(l) => format!("today {} of {}", s.measure.show(s.used), s.measure.show(l)),
                        None => format!("today {}, no limit", s.measure.show(s.used)),
                    };
                    (line, s.over())
                });
                if agent_line(ui, a, &mine, money, top, max_turns, today) {
                    pick = Some(a.id);
                }
            }
            if let Some(id) = pick {
                app.usage_ui.agent = Some(id);
            }
        });
        ui.add_space(gap);
    }

    // ---- rooms: what each room's conversation used
    let rooms = room_rows(app, (app.usage_ui.days > 0).then_some(from));
    if !one && !rooms.is_empty() {
        card(ui, w, |ui| {
            ui.horizontal(|ui| {
                title(ui, "By room");
                ui.label(RichText::new("Every answer given in a room, all its members together.").color(DIM()).size(ts(11.5)));
            });
            ui.add_space(6.0);
            table_row(ui, ["Room", "Answers", "Tokens", "Cost", "Share"], true, None);
            let total: f64 = rooms.iter().map(|r| r.2).sum::<f64>().max(1e-9);
            for (k, (name, n, cost, toks, unpriced)) in rooms.iter().enumerate() {
                let share = (cost / total) as f32;
                let price = if *unpriced && *cost == 0.0 { "unknown".to_string() } else { spend::money(*cost) };
                table_row(ui, [&format!("# {name}"), &n.to_string(), &spend::short_tokens(*toks), &price, &format!("{:.0}%", share * 100.0)], false, Some((slice_tint(k), share)));
            }
        });
        ui.add_space(gap);
    }

    // ---- breakdown table
    card(ui, w, |ui| {
        ui.horizontal(|ui| {
            title(ui, "Breakdown");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut options: Vec<(By, &str)> = vec![(By::Model, "Model")];
                if !one {
                    options.push((By::Agent, "Agent"));
                }
                options.extend([(By::Provider, "Provider"), (By::Day, "Day"), (By::Skill, "Skill")]);
                if one && app.usage_ui.by == By::Agent {
                    app.usage_ui.by = By::Model;
                }
                let mut by = app.usage_ui.by;
                crate::creator::segmented_fixed(ui, &mut by, &options, options.len() as f32 * 92.0);
                app.usage_ui.by = by;
            });
        });
        ui.add_space(10.0);
        let by = app.usage_ui.by;
        let groups = spend::breakdown(&app.spend, f, by);
        let head = match by {
            By::Model => "Model",
            By::Agent => "Agent",
            By::Provider => "Provider",
            By::Day => "Day",
            By::Skill => "Skill",
        };
        table_row(ui, [head, "Cost", "Share", "Tokens", "Cache hit rate"], true, None);
        if groups.is_empty() {
            ui.add_space(10.0);
            ui.label(
                RichText::new(match by {
                    By::Skill => "When an agent opens a skill, it shows here with what those runs used.",
                    _ => "Each run lands here with its cost, tokens and cache hit rate.",
                })
                .color(DIM())
                .size(ts(12.0)),
            );
            ui.add_space(6.0);
        }
        let total = value(&t, money);
        for (k, (name, g)) in groups.iter().enumerate() {
            let cost = if g.priced() { spend::money(g.cost) } else { "no price".into() };
            let share_v = if total > 0.0 { value(g, money) / total } else { 0.0 };
            let share = if total > 0.0 && (!money || g.priced()) { format!("{:.1}%", share_v * 100.0) } else { "-".into() };
            let hit = g.cache_hit().map(|h| format!("{:.1}%", h * 100.0)).unwrap_or_else(|| "-".into());
            let tokens = spend::count(g.tokens());
            let tint = match by {
                By::Provider => provider_tint(name),
                By::Agent => agents.iter().find(|a| a.name == *name).map(|a| a.tint).unwrap_or(DIM()),
                _ => slice_tint(k),
            };
            table_row(ui, [name.as_str(), cost.as_str(), share.as_str(), tokens.as_str(), hit.as_str()], false, Some((tint, share_v as f32)));
        }
    });
    ui.add_space(gap);

    // ---- footer
    ui.horizontal(|ui| {
        if let Some(since) = app.spend_since {
            ui.label(RichText::new(format!("Collecting since {}", spend::long_day(since))).color(DIM()).size(ts(11.5)));
        } else {
            ui.label(RichText::new("Collecting from the next run").color(DIM()).size(ts(11.5)));
        }
    });
    egui::CollapsingHeader::new(RichText::new("About these numbers").color(FOG()).size(ts(12.0))).id_salt("usage_about").show(ui, |ui| {
        ui.label(
            RichText::new(
                "Claude costs are Claude Code's own estimate at API prices. On a Claude subscription you aren't billed per token, so read them as what the same work would cost on the API. \
OpenRouter costs use the price OpenRouter publishes for each model. Models running on this Mac cost nothing. \
Codex, and providers that don't publish prices, are counted in tokens only; switch to Tokens to see them. \
Turns and context come straight from each agent and are live.",
            )
            .color(FOG())
            .size(ts(12.0)),
        );
    });
}

fn delta(now: f64, before: f64) -> String {
    if before <= 0.0 {
        if now > 0.0 { "new this period".into() } else { "nothing yet".into() }
    } else {
        let d = (now - before) / before * 100.0;
        format!("{}{:.0}% on the period before", if d >= 0.0 { "+" } else { "" }, d)
    }
}

// ------------------------------------------------------------------ today

/// The page's first answer: what today cost, and who spent it. One big
/// figure, then each agent who spent anything today with its face and a
/// bar, most first. Everything else on the page is "over time".
fn today_block(ui: &mut egui::Ui, app: &mut App, agents: &[AgentRow]) {
    let day = spend::today();
    let mut by: Vec<(u64, String, Tally)> = Vec::new();
    for r in app.spend.iter().filter(|r| r.day == day) {
        match by.iter_mut().find(|x| x.0 == r.agent_id) {
            Some(x) => x.2.add(&r.t),
            None => {
                let mut t = Tally::default();
                t.add(&r.t);
                by.push((r.agent_id, r.agent.clone(), t));
            }
        }
    }
    by.sort_by(|a, b| b.2.cost.partial_cmp(&a.2.cost).unwrap_or(std::cmp::Ordering::Equal).then(b.2.runs.cmp(&a.2.runs)));
    let total: f64 = by.iter().map(|x| x.2.cost).sum();
    let runs: u32 = by.iter().map(|x| x.2.runs).sum();
    ui.label(RichText::new(format!("{} today", spend::money(total))).color(CREAM()).size(ts(30.0)).family(crate::theme::strong_family()));
    let lead = match by.len() {
        0 => "Nothing has run today.".to_string(),
        1 if total > 0.0 => format!("All of it by {}, in {} run{}.", by[0].1, runs, if runs == 1 { "" } else { "s" }),
        1 => format!("{} ran {} time{} on a plan, with no price.", by[0].1, runs, if runs == 1 { "" } else { "s" }),
        n if total > 0.0 => format!("{} agents, {} runs. {} spent the most.", n, runs, by[0].1),
        n => format!("{} agents, {} runs, none with a price: they ran on a plan.", n, runs),
    };
    ui.label(RichText::new(lead).color(FOG()).size(ts(15.0)));
    if by.is_empty() {
        return;
    }
    ui.add_space(12.0);
    let top = by.iter().map(|x| x.2.cost).fold(0.0_f64, f64::max).max(1e-9);
    let w = ui.available_width().min(720.0);
    for (id, name, t) in &by {
        let a = agents.iter().find(|a| a.id == *id);
        let row_h = 44.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, 8.0, BG_CARD());
        }
        let fr = Rect::from_min_size(rect.min + Vec2::new(4.0, 6.0), Vec2::splat(32.0));
        match a {
            Some(a) => crate::home::face(ui, fr, a.seed, a.palette, false),
            None => {
                p.circle_filled(fr.center(), 14.0, BG_CARD_HI());
            }
        }
        let name_g = p.layout_no_wrap(name.clone(), egui::FontId::new(ts(15.0), crate::theme::strong_family()), CREAM());
        let name_w = name_g.size().x;
        p.galley(Pos2::new(rect.left() + 48.0, rect.center().y - name_g.size().y / 2.0), name_g, CREAM());
        let amount = if t.priced() || t.cost > 0.0 { spend::money(t.cost) } else { format!("{} run{}", t.runs, if t.runs == 1 { "" } else { "s" }) };
        let amt_g = p.layout_no_wrap(amount.clone(), text_font(15.0), CREAM());
        let amt_w = amt_g.size().x;
        p.galley(Pos2::new(rect.right() - 8.0 - amt_w, rect.center().y - amt_g.size().y / 2.0), amt_g, CREAM());
        let bar_l = rect.left() + 48.0 + name_w.max(120.0) + 16.0;
        let bar_r = rect.right() - 8.0 - amt_w.max(70.0) - 16.0;
        if bar_r > bar_l + 20.0 {
            let tint = a.map(|a| a.tint).unwrap_or(DIM());
            let bar = Rect::from_min_max(Pos2::new(bar_l, rect.center().y - 4.0), Pos2::new(bar_r, rect.center().y + 4.0));
            p.rect_filled(bar, 4.0, BG_CARD_HI());
            let f = (t.cost / top).clamp(0.0, 1.0) as f32;
            if f > 0.0 {
                p.rect_filled(Rect::from_min_max(bar.min, Pos2::new(bar.left() + (bar.width() * f).max(8.0), bar.bottom())), 4.0, tint);
            }
        }
        let resp = resp.on_hover_text(format!("{}: {} runs, {} tokens. Click to see only {}.", name, t.runs, spend::count(t.tokens()), name));
        crate::widgets::named(ui, &resp, egui::WidgetType::Button, &format!("{}, {} today", name, amount), None);
        if resp.clicked() {
            app.usage_ui.agent = Some(*id);
        }
    }
}

// ------------------------------------------------------------------ pieces

fn header(ui: &mut egui::Ui, app: &mut App, agents: &[AgentRow]) {
    // the title and its line, then the controls: beside them when there is
    // room for both, on a row of their own when there isn't
    let subtitle = "For all of them or one at a time.";
    let text_w = ui.painter().layout_no_wrap(subtitle.to_string(), text_font(12.5), FOG()).size().x;
    let controls_w = crate::creator::segmented_width(ui, &[(false, "Cost"), (true, "Tokens")], 150.0)
        + crate::creator::segmented_width(ui, &[(7, "7 days"), (30, "30 days"), (90, "90 days"), (0, "All")], 300.0)
        + 236.0
        + 40.0;
    let side_by_side = ui.available_width() >= text_w + controls_w;
    let title = |ui: &mut egui::Ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Over time").color(CREAM()).size(ts(20.0)).family(crate::theme::strong_family()).strong());
            ui.label(RichText::new(subtitle).color(FOG()).size(ts(12.5)));
        });
    };
    if !side_by_side {
        title(ui);
        ui.add_space(8.0);
    }
    ui.horizontal(|ui| {
        if side_by_side {
            title(ui);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let mut tokens = app.usage_ui.tokens;
            crate::creator::segmented_fixed(ui, &mut tokens, &[(false, "Cost"), (true, "Tokens")], 150.0);
            app.usage_ui.tokens = tokens;
            let mut days = app.usage_ui.days;
            crate::creator::segmented_fixed(ui, &mut days, &[(7, "7 days"), (30, "30 days"), (90, "90 days"), (0, "All")], 300.0);
            app.usage_ui.days = days;
            let current = app.usage_ui.agent.and_then(|id| agents.iter().find(|a| a.id == id)).map(|a| a.name.clone()).unwrap_or_else(|| "All agents".into());
            let combo = { let combo_shown = egui::ComboBox::from_id_salt("usage_agent")
                .width(220.0)
                .height(420.0)
                .selected_text(RichText::new(current).size(ts(13.0)).color(CREAM()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut app.usage_ui.agent, None, RichText::new("All agents").size(ts(13.0)));
                    ui.separator();
                    for a in agents {
                        let label = if a.deleted { format!("{} (deleted)", a.name) } else { a.name.clone() };
                        ui.selectable_value(&mut app.usage_ui.agent, Some(a.id), RichText::new(label).size(ts(13.0)));
                    }
                }); crate::widgets::name_only(ui, &combo_shown.response, "Show usage for"); combo_shown };
            named(ui, &combo.response, egui::WidgetType::ComboBox, "Show usage for", None);
        });
    });
}

fn card(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    card_h(ui, width, 0.0, add);
}

/// A card at least `min_h` tall, so cards side by side line up.
fn card_h(ui: &mut egui::Ui, width: f32, min_h: f32, add: impl FnOnce(&mut egui::Ui)) {
    // a block of the page, set apart by space and a hairline above, not a box
    let top = ui.cursor().top();
    let x = ui.cursor().left()..=ui.cursor().left() + width - 2.0;
    ui.painter().hline(x, top, Stroke::new(1.0_f32, BG_LINE()));
    egui::Frame::none()
        .inner_margin(egui::Margin { left: 0.0, right: 18.0, top: 14.0, bottom: 18.0 })
        .show(ui, |ui| {
            ui.set_width(width - 38.0);
            ui.set_min_height((min_h - 38.0).max(0.0));
            ui.vertical(add);
        });
}

fn title(ui: &mut egui::Ui, t: &str) {
    ui.label(RichText::new(t).color(CREAM()).size(ts(15.0)).family(crate::theme::strong_family()).strong());
}

fn legend(ui: &mut egui::Ui, name: &str, c: Color32) {
    ui.label(RichText::new(name).color(FOG()).size(ts(11.5)));
    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 4.0, c);
}

fn small_toggle(ui: &mut egui::Ui, label: &str, on: bool) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).size(ts(11.5)).color(if on { CREAM() } else { DIM() }))
            .fill(if on { BG_CARD_HI() } else { Color32::TRANSPARENT })
            .stroke(Stroke::new(1.0_f32, if on { BG_LINE() } else { Color32::TRANSPARENT }))
            .rounding(R_INNER),
    )
    .clicked()
}

#[allow(clippy::too_many_arguments)]
fn kpi(ui: &mut egui::Ui, width: f32, label: &str, big: &str, sub: &str, line: &[f64], tint: Color32, ring: Option<f64>, bars: Option<&[(f64, Color32)]>) {
    card_h(ui, width, 172.0, |ui| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 3.5, tint);
            ui.label(RichText::new(label).color(FOG()).size(ts(12.5)));
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.set_height(36.0);
            ui.label(RichText::new(big).color(CREAM()).size(ts(28.0)).family(crate::theme::strong_family()).strong());
            if let Some(share) = ring {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                    ring_gauge(ui.painter(), r.center(), 15.0, 4.5, share as f32, tint);
                });
            }
        });
        ui.label(RichText::new(sub).color(DIM()).size(ts(11.0)));
        ui.add_space(if ring.is_some() { 0.0 } else { 6.0 });
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
        if let Some(bars) = bars {
            // one small bar per agent, in its own colour
            let max = bars.iter().map(|b| b.0).fold(0.0, f64::max).max(1.0);
            let n = bars.len().max(1) as f32;
            let slot = (r.width() / n).min(26.0);
            for (k, (v, c)) in bars.iter().enumerate() {
                let h = ((r.height() - 2.0) * (*v / max) as f32).max(2.0);
                let x = r.left() + slot * k as f32;
                ui.painter().rect_filled(Rect::from_min_max(egui::pos2(x + 2.0, r.bottom() - h), egui::pos2(x + slot - 2.0, r.bottom())), 2.0, *c);
            }
        } else if ring.is_none() {
            sparkline(ui.painter(), r, line, tint);
        } else {
            // a thin bar: cached share of the prompt
            let bar = Rect::from_min_size(egui::pos2(r.left(), r.center().y - 3.0), Vec2::new(r.width(), 6.0));
            ui.painter().rect_filled(bar, 3.0, faint(tint, 30));
            let fill = Rect::from_min_size(bar.min, Vec2::new(bar.width() * ring.unwrap_or(0.0) as f32, 6.0));
            ui.painter().rect_filled(fill, 3.0, tint);
        }
    });
}

fn sparkline(p: &egui::Painter, r: Rect, v: &[f64], tint: Color32) {
    let max = v.iter().cloned().fold(0.0, f64::max);
    if v.len() < 2 {
        return;
    }
    let pts: Vec<Pos2> = v
        .iter()
        .enumerate()
        .map(|(k, x)| {
            let fx = k as f32 / (v.len() - 1) as f32;
            let fy = if max > 0.0 { (*x / max) as f32 } else { 0.0 };
            egui::pos2(r.left() + fx * r.width(), r.bottom() - 2.0 - fy * (r.height() - 4.0))
        })
        .collect();
    if max <= 0.0 {
        // a flat, dotted baseline until there's something to draw
        let mut x = r.left();
        while x < r.right() {
            p.line_segment([egui::pos2(x, r.bottom() - 2.0), egui::pos2((x + 4.0).min(r.right()), r.bottom() - 2.0)], Stroke::new(1.5_f32, faint(tint, 70)));
            x += 8.0;
        }
        return;
    }
    // soft area under the line
    let mut area = pts.clone();
    area.push(egui::pos2(r.right(), r.bottom()));
    area.push(egui::pos2(r.left(), r.bottom()));
    for k in 0..pts.len() - 1 {
        let quad = vec![pts[k], pts[k + 1], egui::pos2(pts[k + 1].x, r.bottom()), egui::pos2(pts[k].x, r.bottom())];
        p.add(Shape::convex_polygon(quad, faint(tint, 28), Stroke::NONE));
    }
    p.add(Shape::line(pts.clone(), Stroke::new(2.0_f32, tint)));
    if let Some(last) = pts.last() {
        p.circle_filled(*last, 3.0, tint);
    }
}

fn arc_points(c: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = (((a1 - a0).abs() / 0.05) as usize).max(2);
    (0..=n).map(|k| {
        let a = a0 + (a1 - a0) * k as f32 / n as f32;
        egui::pos2(c.x + r * a.cos(), c.y + r * a.sin())
    }).collect()
}

fn ring_gauge(p: &egui::Painter, c: Pos2, r: f32, w: f32, share: f32, tint: Color32) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    p.add(Shape::line(arc_points(c, r, 0.0, TAU), Stroke::new(w, faint(tint, 34))));
    if share > 0.001 {
        p.add(Shape::line(arc_points(c, r, -FRAC_PI_2, -FRAC_PI_2 + TAU * share.min(1.0)), Stroke::new(w, tint)));
    }
}

fn donut(ui: &mut egui::Ui, groups: &[(String, Tally, Color32)], t: &Tally, money: bool) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let total: f64 = groups.iter().map(|(_, g, _)| value(g, money)).sum();
    ui.horizontal(|ui| {
        let size = 170.0;
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        let p = ui.painter();
        let c = r.center();
        let rad = size / 2.0 - 14.0;
        let w = 22.0;
        p.add(Shape::line(arc_points(c, rad, 0.0, TAU), Stroke::new(w, faint(FOG(), 22))));
        let mut a = -FRAC_PI_2;
        let mut hovered: Option<String> = None;
        if total > 0.0 {
            for (name, g, col) in groups {
                let share = (value(g, money) / total) as f32;
                if share <= 0.0 {
                    continue;
                }
                let a1 = a + TAU * share;
                let gapped = if groups.len() > 1 { (a + 0.02, (a1 - 0.02).max(a + 0.021)) } else { (a, a1) };
                p.add(Shape::line(arc_points(c, rad, gapped.0, gapped.1), Stroke::new(w, *col)));
                if let Some(h) = resp.hover_pos() {
                    let d = h - c;
                    let ang = d.y.atan2(d.x);
                    let mut ang = if ang < -FRAC_PI_2 { ang + TAU } else { ang };
                    if ang > -FRAC_PI_2 + TAU {
                        ang -= TAU;
                    }
                    if (d.length() - rad).abs() < w && ang >= a && ang < a1 {
                        hovered = Some(format!("{name}\n{} \u{00b7} {:.1}%", show(value(g, money), money), share * 100.0));
                    }
                }
                a = a1;
            }
        }
        let center = if total > 0.0 { show(total, money) } else if money { "US$0".into() } else { "0".into() };
        // the two lines in the ring's middle, spaced by their real heights
        let (big_h, small_h) = ui.fonts(|f| (f.row_height(&text_font(18.0)), f.row_height(&text_font(10.5))));
        let gap = (big_h + small_h) / 2.0 + 1.0;
        let top = -gap * small_h / (big_h + small_h) - 2.0;
        p.text(c + Vec2::new(0.0, top.min(-8.0)), Align2::CENTER_CENTER, center, text_font(18.0), CREAM());
        p.text(
            c + Vec2::new(0.0, (top + gap).max(14.0)),
            Align2::CENTER_CENTER,
            if total > 0.0 { format!("{} runs", t.runs) } else { "fills as agents run".into() },
            text_font(10.5),
            DIM(),
        );
        if let Some(h) = hovered {
            resp.on_hover_text(h);
        }
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.add_space(10.0);
            if groups.is_empty() || total <= 0.0 {
                ui.label(RichText::new(if money && !groups.is_empty() { "No priced runs yet. Switch to Tokens to split them." } else { "Each slice is a share of the total, once there is one." }).color(DIM()).size(ts(11.5)));
            }
            for (name, g, col) in groups.iter().take(7) {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 14.0), Sense::hover());
                    ui.painter().rect_filled(Rect::from_center_size(r.center(), Vec2::splat(9.0)), 2.5, *col);
                    ui.label(RichText::new(crate::truncate(name, 18)).color(CREAM()).size(ts(12.0)));
                    let share = if total > 0.0 { format!("{:.0}%", value(g, money) / total * 100.0) } else { "-".into() };
                    ui.label(RichText::new(share).color(DIM()).size(ts(11.5)));
                });
            }
            if groups.len() > 7 {
                ui.label(RichText::new(format!("and {} more", groups.len() - 7)).color(DIM()).size(ts(11.0)));
            }
        });
    });
}

fn stacked_chart(ui: &mut egui::Ui, from: i64, days: &[Vec<Tally>], names: &[String], money: bool, height: f32, empty: bool, limit: Option<(f64, String)>) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let p = ui.painter_at(rect);
    let totals: Vec<f64> = days.iter().map(|d| d.iter().map(|t| value(t, money)).sum()).collect();
    let peak = totals.iter().cloned().fold(0.0, f64::max);
    // the limit line joins the scale only when it's near the bars; far above,
    // it would flatten them, so it's named in the corner instead
    let line_in = limit.as_ref().filter(|(l, _)| peak > 0.0 && *l <= peak * 1.6).map(|(l, _)| *l);
    let max = peak.max(line_in.unwrap_or(0.0) * 1.08);
    let font = text_font(10.5);
    let axis_w = if max > 0.0 { p.layout_no_wrap(show(max, money), font.clone(), DIM()).size().x + 12.0 } else { 34.0 };
    let plot = Rect::from_min_max(egui::pos2(rect.left() + axis_w, rect.top() + 6.0), egui::pos2(rect.right() - 18.0, rect.bottom() - 22.0));
    for k in 0..=4 {
        let y = plot.bottom() - plot.height() * k as f32 / 4.0;
        p.line_segment([egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)], Stroke::new(1.0_f32, if k == 0 { BG_LINE() } else { faint(FOG(), 18) }));
        if max > 0.0 && k > 0 {
            p.text(egui::pos2(plot.left() - 8.0, y), Align2::RIGHT_CENTER, show(max * k as f64 / 4.0, money), font.clone(), DIM());
        }
    }
    let n = days.len().max(1) as f32;
    let slot = plot.width() / n;
    let bw = (slot * 0.64).clamp(3.0, 30.0);
    let mut tip: Option<String> = None;
    for (k, d) in days.iter().enumerate() {
        let x = plot.left() + slot * (k as f32 + 0.5);
        let day = from + k as i64;
        if max <= 0.0 {
            // ghost bars: where the days will fill in
            let ghost = 0.18 + 0.5 * (((k * 37 + 11) % 17) as f32 / 17.0);
            let h = plot.height() * ghost * 0.6;
            let bar = Rect::from_min_size(egui::pos2(x - bw / 2.0, plot.bottom() - h), Vec2::new(bw, h));
            p.rect_filled(bar, egui::Rounding::same((bw / 2.0).min(4.0)), faint(FOG(), 14));
        } else {
            let mut y = plot.bottom();
            for (s, t) in d.iter().enumerate() {
                let v = value(t, money);
                if v <= 0.0 {
                    continue;
                }
                let h = (plot.height() * (v / max) as f32).max(2.0);
                let bar = Rect::from_min_max(egui::pos2(x - bw / 2.0, y - h), egui::pos2(x + bw / 2.0, y));
                p.rect_filled(bar, egui::Rounding::same(2.0), provider_tint(&names[s]));
                y -= h;
            }
            // over the limit that day: the one red thing on the chart
            if limit.as_ref().is_some_and(|(l, _)| totals[k] >= *l && totals[k] > 0.0) {
                let stack = Rect::from_min_max(egui::pos2(x - bw / 2.0 - 2.0, y - 2.0), egui::pos2(x + bw / 2.0 + 2.0, plot.bottom()));
                p.rect_stroke(stack, egui::Rounding::same(3.0), Stroke::new(1.5_f32, CORAL()));
            }
        }
        if let Some(h) = resp.hover_pos() {
            if (h.x - x).abs() <= slot / 2.0 && max > 0.0 {
                p.rect_filled(Rect::from_center_size(egui::pos2(x, plot.center().y), Vec2::new(slot, plot.height())), 2.0, wash(10));
                let mut lines = vec![spend::long_day(day)];
                for (s, t) in d.iter().enumerate() {
                    if t.runs > 0 {
                        lines.push(format!("{}: {} \u{00b7} {} run{}", names[s], if money && !t.priced() { "no price".into() } else { show(value(t, money), money) }, t.runs, if t.runs == 1 { "" } else { "s" }));
                    }
                }
                if lines.len() == 1 {
                    lines.push("nothing".into());
                }
                if let Some((l, who)) = &limit {
                    if totals[k] >= *l && totals[k] > 0.0 {
                        lines.push(format!("Over {who} ({})", show(*l, money)));
                    }
                }
                tip = Some(lines.join("\n"));
            }
        }
    }
    let step = ((days.len() as f32 / 6.0).ceil() as usize).max(1);
    for k in 0..days.len() {
        if (days.len() - 1 - k) % step == 0 {
            let x = plot.left() + slot * (k as f32 + 0.5);
            p.text(egui::pos2(x, plot.bottom() + 6.0), Align2::CENTER_TOP, spend::short_day(from + k as i64), font.clone(), DIM());
        }
    }
    if limit.is_some() {
        let text = "limit".to_string();
        match line_in {
            Some(lv) => {
                let y = plot.bottom() - plot.height() * (lv / max) as f32;
                let mut x = plot.left();
                while x < plot.right() {
                    p.line_segment([egui::pos2(x, y), egui::pos2((x + 6.0).min(plot.right()), y)], Stroke::new(1.0_f32, FOG()));
                    x += 10.0;
                }
                p.text(egui::pos2(plot.right(), y - 3.0), Align2::RIGHT_BOTTOM, text, font.clone(), FOG());
            }
            // far above the bars: named in the card's title row instead
            None => {}
        }
    }
    if max <= 0.0 {
        let msg = if empty { "Your first runs will show up here" } else { "No priced runs in these days. Switch to Tokens to see them." };
        let g = p.layout_no_wrap(msg.to_string(), text_font(12.5), FOG());
        let box_r = Rect::from_center_size(plot.center(), g.size() + Vec2::new(28.0, 16.0));
        let _ = box_r;
        p.galley(box_r.center() - g.size() / 2.0, g, FOG());
    }
    if let Some(t) = tip {
        resp.on_hover_text(t);
    }
}

fn token_mix(ui: &mut egui::Ui, t: &Tally) {
    let parts = [
        ("Cache reads", t.cached, LAUREL()),
        ("Fresh input", t.input, BLUE()),
        ("Cache writes", t.cache_write, IRIS()),
        ("Output", t.output, AMBER()),
    ];
    let total: u64 = parts.iter().map(|p| p.1).sum();
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 9.0, faint(FOG(), 18));
    if total > 0 {
        let mut x = r.left();
        for (k, (_, v, c)) in parts.iter().enumerate() {
            if *v == 0 {
                continue;
            }
            let w = r.width() * (*v as f32 / total as f32);
            let seg = Rect::from_min_max(egui::pos2(x, r.top()), egui::pos2((x + w).min(r.right()), r.bottom()));
            let round = egui::Rounding {
                nw: if x <= r.left() + 0.5 { 9.0 } else { 0.0 },
                sw: if x <= r.left() + 0.5 { 9.0 } else { 0.0 },
                ne: if k == parts.len() - 1 || x + w >= r.right() - 0.5 { 9.0 } else { 0.0 },
                se: if k == parts.len() - 1 || x + w >= r.right() - 0.5 { 9.0 } else { 0.0 },
            };
            p.rect_filled(seg, round, *c);
            x += w;
        }
    }
    ui.add_space(14.0);
    let cols = 2;
    let w = ui.available_width() / cols as f32;
    for chunk in parts.chunks(cols) {
        ui.horizontal(|ui| {
            for (name, v, c) in chunk {
                ui.allocate_ui_with_layout(Vec2::new(w - 8.0, 44.0), Layout::left_to_right(Align::Min), |ui| {
                    // a dot, as in every other legend (no coloured side bars)
                    let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, ts(11.5) + 4.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.0, *c);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(*name).color(FOG()).size(ts(11.5)));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(spend::count(*v)).color(CREAM()).size(ts(17.0)).family(crate::theme::strong_family()).strong());
                            if total > 0 {
                                ui.label(RichText::new(format!("{:.0}%", *v as f64 / total as f64 * 100.0)).color(DIM()).size(ts(11.0)));
                            }
                        });
                    });
                });
            }
        });
        ui.add_space(6.0);
    }
}

fn heatmap(ui: &mut egui::Ui, app: &App, f: Filter, today: i64) {
    let weeks = 12;
    // weeks start on Monday; day 0 (1970-01-01) was a Thursday
    let weekday = |d: i64| ((d + 3).rem_euclid(7)) as usize; // 0 = Monday
    let last_monday = today - weekday(today) as i64;
    let first = last_monday - (weeks as i64 - 1) * 7;
    let series = spend::daily(&app.spend, f, first, today);
    let max = series.iter().map(|(_, t)| t.runs).max().unwrap_or(0);
    let avail = ui.available_width() - 34.0;
    let cell = ((avail / weeks as f32) - 4.0).clamp(10.0, 30.0);
    let step = cell + 4.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(34.0 + step * weeks as f32, step * 7.0 + 18.0), Sense::hover());
    let p = ui.painter();
    for (k, name) in ["Mon", "", "Wed", "", "Fri", "", ""].iter().enumerate() {
        if !name.is_empty() {
            p.text(egui::pos2(r.left(), r.top() + k as f32 * step + cell / 2.0), Align2::LEFT_CENTER, *name, text_font(10.0), DIM());
        }
    }
    let accent = accent_bright();
    let mut tip: Option<String> = None;
    for (k, (day, t)) in series.iter().enumerate() {
        let wk = k / 7;
        let dy = weekday(*day);
        let pos = egui::pos2(r.left() + 34.0 + wk as f32 * step, r.top() + dy as f32 * step);
        let cr = Rect::from_min_size(pos, Vec2::splat(cell));
        let fill = if t.runs == 0 {
            faint(FOG(), 16)
        } else {
            let lvl = (t.runs as f32 / max.max(1) as f32).clamp(0.0, 1.0);
            faint(accent, (70.0 + lvl * 185.0) as u8)
        };
        p.rect_filled(cr, 3.0, fill);
        if *day == today {
            p.rect_stroke(cr, 3.0, Stroke::new(1.0_f32, CREAM()));
        }
        if resp.hover_pos().is_some_and(|h| cr.contains(h)) {
            tip = Some(format!("{}: {} run{}", spend::long_day(*day), t.runs, if t.runs == 1 { "" } else { "s" }));
        }
    }
    // month names under the first week of each month
    let mut last_month = -1;
    for wk in 0..weeks {
        let d = first + wk as i64 * 7;
        let (_, m, _) = spend::civil_from_days(d);
        if m != last_month {
            last_month = m;
            p.text(egui::pos2(r.left() + 34.0 + wk as f32 * step, r.bottom() - 12.0), Align2::LEFT_CENTER, spend::short_day(d).split(' ').nth(1).unwrap_or(""), text_font(10.0), DIM());
        }
    }
    if let Some(t) = tip {
        resp.on_hover_text(t);
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Less").color(DIM()).size(ts(10.5)));
        for a in [16u8, 90, 150, 210, 255] {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
            ui.painter().rect_filled(r, 2.5, if a == 16 { faint(FOG(), 16) } else { faint(accent, a) });
        }
        ui.label(RichText::new("More").color(DIM()).size(ts(10.5)));
    });
}

/// One agent in the list: face, name, its share as a bar, turns, context ring.
fn agent_line(ui: &mut egui::Ui, a: &AgentRow, t: &Tally, money: bool, top: f64, max_turns: u32, today: Option<(String, bool)>) -> bool {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 58.0), Sense::click());
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, &format!("{}, {} runs: open its usage", a.name, t.runs), None);
    if resp.hovered() {
        ui.painter().rect_filled(r, 10.0, wash(8));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = &ui.painter().clone();
    let face = Rect::from_center_size(egui::pos2(r.left() + 24.0, r.center().y), Vec2::splat(34.0));
    if a.deleted {
        p.circle_filled(face.center(), 16.0, BG_CARD_HI());
    } else {
        crate::icons::draw_avatar(p, face, a.seed, a.palette);
    }
    let name_x = r.left() + 54.0;
    let name_w = (w * 0.24).clamp(150.0, 280.0);
    let half = ui.fonts(|f| f.row_height(&text_font(13.5))) * 0.55;
    p.text(egui::pos2(name_x, r.center().y - half), Align2::LEFT_CENTER, crate::truncate(&a.name, 28), text_font(13.5), if a.deleted { FOG() } else { CREAM() });
    p.text(egui::pos2(name_x, r.center().y + half), Align2::LEFT_CENTER, crate::truncate(&a.engine, 34), text_font(10.5), DIM());
    // The right side, measured from the right edge: the context ring, the
    // turns (number and a small bar under it), then the money column as
    // wide as its longest line. The share bar takes what is left.
    let label = if money && t.runs > 0 && !t.priced() { "no price".to_string() } else if t.runs == 0 { "no runs yet".into() } else { show(value(t, money), money) };
    let width = |s: &str, size: f32| ui.fonts(|f| f.layout_no_wrap(s.to_string(), text_font(size), CREAM()).size().x);
    let ring_l = r.right() - 52.0;
    let turns_w = width(&format!("{} turns", a.turns), 11.0).max(56.0);
    let tx = ring_l - 12.0 - turns_w;
    let money_w = width(&label, 12.5).max(today.as_ref().map(|(l, _)| width(l, 10.5)).unwrap_or(0.0));
    let money_x = tx - 16.0 - money_w;
    let bar_l = name_x + name_w;
    let bar_r = (money_x - 14.0).max(bar_l + 40.0);
    let v = value(t, money);
    let track = Rect::from_min_max(egui::pos2(bar_l, r.center().y - 5.0), egui::pos2(bar_r, r.center().y + 5.0));
    p.rect_filled(track, 5.0, faint(FOG(), 16));
    if top > 0.0 && v > 0.0 {
        let fill = Rect::from_min_size(track.min, Vec2::new((track.width() * (v / top) as f32).max(6.0), track.height()));
        p.rect_filled(fill, 5.0, a.tint);
    }
    let money_x = money_x.max(bar_r + 14.0);
    match &today {
        Some((line, over)) => {
            // two lines, each half a line from the middle, so they never touch
            let half = ui.fonts(|f| f.row_height(&text_font(12.5))) * 0.55;
            p.text(egui::pos2(money_x, r.center().y - half), Align2::LEFT_CENTER, label, text_font(12.5), CREAM());
            p.text(egui::pos2(money_x, r.center().y + half), Align2::LEFT_CENTER, line, text_font(10.5), if *over { CORAL() } else { DIM() });
        }
        None => {
            p.text(egui::pos2(money_x, r.center().y), Align2::LEFT_CENTER, label, text_font(12.5), CREAM());
        }
    }
    // turns, as a tiny bar
    p.text(egui::pos2(tx, r.center().y - 8.0), Align2::LEFT_CENTER, format!("{} turns", a.turns), text_font(11.0), FOG());
    let tw = turns_w;
    let tr = Rect::from_min_size(egui::pos2(tx, r.center().y + 6.0), Vec2::new(tw, 4.0));
    p.rect_filled(tr, 2.0, faint(FOG(), 16));
    p.rect_filled(Rect::from_min_size(tr.min, Vec2::new(tw * a.turns as f32 / max_turns as f32, 4.0)), R_BAR, BLUE());
    // context ring
    let share = if a.window > 0 { a.used as f32 / a.window as f32 } else { 0.0 };
    let col = if share > 0.85 { CORAL() } else if share > 0.62 { AMBER() } else { LAUREL() };
    let c = egui::pos2(r.right() - 26.0, r.center().y);
    ring_gauge(p, c, 15.0, 4.0, share, col);
    p.text(c, Align2::CENTER_CENTER, format!("{:.0}%", share * 100.0), text_font(9.5), FOG());
    let resp = resp.on_hover_text(format!(
        "{}\n{} \u{00b7} {} turns \u{00b7} {} compactions\nContext: {} of {} tokens in use\nClick to see only this agent",
        a.name,
        crate::widgets::md_plain(&a.role),
        a.turns,
        a.compacted,
        spend::count(a.used as u64),
        spend::count(a.window as u64)
    ));
    resp.clicked()
}

/// The chosen agent's own card: face, who it is, its numbers and context.
fn agent_hero(ui: &mut egui::Ui, a: &AgentRow, t: &Tally, money: bool) {
    let w = ui.available_width() - 10.0;
    card(ui, w, |ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 76.0), Sense::hover());
        let p = ui.painter();
        let face = Rect::from_min_size(egui::pos2(r.left(), r.center().y - 34.0), Vec2::splat(68.0));
        crate::icons::draw_avatar(p, face, a.seed, a.palette);
        let x = face.right() + 16.0;
        // numbers on the right, measured from the right edge
        let stats: Vec<(String, &str)> = vec![
            (
                if money { if t.priced() || t.runs == 0 { spend::money(t.cost) } else { "no price".into() } } else { spend::count(t.tokens()) },
                if money { "spent" } else { "tokens" },
            ),
            (t.runs.to_string(), "runs"),
            (a.turns.to_string(), "turns"),
            (a.compacted.to_string(), "compactions"),
            (a.memories.to_string(), "memories"),
        ];
        let col_w = 104.0;
        let ring_w = 90.0;
        let stats_left = r.right() - ring_w - col_w * stats.len() as f32;
        let text_w = (stats_left - x - 16.0).max(120.0);
        let chars = (text_w / 7.0) as usize;
        p.text(egui::pos2(x, r.center().y - 20.0), Align2::LEFT_CENTER, crate::truncate(&a.name, chars.max(10)), text_font(20.0), CREAM());
        p.text(egui::pos2(x, r.center().y + 4.0), Align2::LEFT_CENTER, crate::truncate(&a.role, chars.max(10)), text_font(12.0), FOG());
        p.text(egui::pos2(x, r.center().y + 24.0), Align2::LEFT_CENTER, crate::truncate(&a.engine, chars.max(10)), text_font(12.0), a.tint);
        for (k, (big, small)) in stats.iter().enumerate() {
            let cx = stats_left + col_w * (k as f32 + 0.5);
            p.text(egui::pos2(cx, r.center().y - 8.0), Align2::CENTER_CENTER, big, text_font(22.0), CREAM());
            p.text(egui::pos2(cx, r.center().y + 18.0), Align2::CENTER_CENTER, *small, text_font(11.0), DIM());
            if k > 0 {
                let lx = stats_left + col_w * k as f32;
                p.line_segment([egui::pos2(lx, r.top() + 14.0), egui::pos2(lx, r.bottom() - 14.0)], Stroke::new(1.0_f32, BG_LINE()));
            }
        }
        let share = if a.window > 0 { a.used as f32 / a.window as f32 } else { 0.0 };
        let col = if share > 0.85 { CORAL() } else if share > 0.62 { AMBER() } else { LAUREL() };
        let c = egui::pos2(r.right() - ring_w / 2.0, r.center().y - 6.0);
        ring_gauge(p, c, 26.0, 7.0, share, col);
        p.text(c, Align2::CENTER_CENTER, format!("{:.0}%", share * 100.0), text_font(13.0), CREAM());
        p.text(egui::pos2(c.x, r.bottom() - 4.0), Align2::CENTER_CENTER, "context", text_font(10.5), DIM());
    });
}

/// Each room's answers in the period: (name, answers, cost, tokens, any unpriced), costliest first.
fn room_rows(app: &App, from: Option<i64>) -> Vec<(String, usize, f64, u64, bool)> {
    let mut v: Vec<(String, usize, f64, u64, bool)> = Vec::new();
    for c in &app.channels {
        let jobs: Vec<&spend::JobCost> = app.job_costs.iter().filter(|j| j.room == Some(c.id) && from.is_none_or(|f| j.day >= f)).collect();
        if jobs.is_empty() {
            continue;
        }
        let name = c.name.trim_start_matches('#').trim().to_string();
        v.push((name, jobs.len(), jobs.iter().map(|j| j.cost).sum(), jobs.iter().map(|j| j.tokens).sum(), jobs.iter().any(|j| j.unpriced)));
    }
    v.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    v
}

fn table_row(ui: &mut egui::Ui, cells: [&str; 5], head: bool, bar: Option<(Color32, f32)>) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, if head { 24.0 } else { 36.0 }), Sense::hover());
    let p = ui.painter();
    let font = text_font(if head { 11.5 } else { 13.0 });
    let col = |k: usize| if head { DIM() } else if k == 0 { CREAM() } else { FOG() };
    let num_w = (w * 0.13).clamp(80.0, 140.0);
    let name_w = w - num_w * 4.0;
    let mut x0 = r.left();
    if let Some((tint, share)) = bar {
        p.rect_filled(Rect::from_center_size(egui::pos2(r.left() + 5.0, r.center().y - 4.0), Vec2::splat(9.0)), 2.5, tint);
        x0 += 18.0;
        // a thin share line under the name
        let track = Rect::from_min_size(egui::pos2(x0, r.center().y + 9.0), Vec2::new((name_w - 40.0).max(40.0), 3.0));
        p.rect_filled(track, 1.5, faint(FOG(), 14));
        p.rect_filled(Rect::from_min_size(track.min, Vec2::new(track.width() * share.clamp(0.0, 1.0), 3.0)), 1.5, tint);
    }
    let y = if bar.is_some() { r.center().y - 4.0 } else { r.center().y };
    let first = crate::truncate(cells[0], ((name_w / 7.5) as usize).max(8));
    p.text(egui::pos2(x0, y), Align2::LEFT_CENTER, first, font.clone(), col(0));
    for (k, cell) in cells.iter().enumerate().skip(1) {
        let x = r.left() + name_w + num_w * k as f32;
        p.text(egui::pos2(x, y), Align2::RIGHT_CENTER, *cell, font.clone(), col(k));
    }
    if head {
        let y = r.bottom() - 1.0;
        p.line_segment([egui::pos2(r.left(), y), egui::pos2(r.right(), y)], Stroke::new(1.0_f32, BG_LINE()));
    }
}
