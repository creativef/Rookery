// Rookery — the Roost card: one answer, or one room's exchange, as a
// picture worth sending to a friend. The question, the birds that answered,
// their key lines, and how long it took. Saved as a PNG in Downloads and put
// on the clipboard; nothing is uploaded. Paths, keys and code never go on it.

use std::cell::RefCell;

use egui::{Align2, Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};

use crate::icons::Icon;
use crate::model::{App, MsgKind, Speaker};
use crate::theme::*;
use crate::widgets::*;

/// What the card is made from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    /// A room; with a message id, the exchange that message belongs to.
    Room(u64, Option<u64>),
    /// One agent's answer: agent id, message id.
    Answer(u64, u64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub who: String,
    pub seed: u64,
    pub palette: usize,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// "# first-roost" or "Wren".
    pub kicker: String,
    pub question: String,
    pub lines: Vec<Line>,
    /// "3 agents · 3 answers · 6 min".
    pub foot: String,
}

thread_local! {
    static OPEN: RefCell<Option<Source>> = const { RefCell::new(None) };
    /// The card's place on screen, waiting for the screenshot to come back.
    static CAPTURE: RefCell<Option<Rect>> = const { RefCell::new(None) };
}

pub fn open(src: Source) {
    OPEN.with(|o| *o.borrow_mut() = Some(src));
}

pub fn close() {
    OPEN.with(|o| *o.borrow_mut() = None);
    CAPTURE.with(|c| *c.borrow_mut() = None);
}

// ------------------------------------------------------------------ making it

/// Most characters of the question and of each line.
const QUESTION_MAX: usize = 180;
const LINE_MAX: usize = 210;
const ANSWER_MAX: usize = 520;

pub fn build(app: &App, src: Source) -> Option<Card> {
    match src {
        Source::Answer(agent, mid) => {
            let a = app.agents.iter().find(|a| a.id == agent)?;
            let at = a.messages.iter().position(|m| m.id == mid)?;
            let ans = &a.messages[at];
            let question = a.messages[..at].iter().rev().find(|m| m.speaker == Speaker::Me).map(|m| m.text.as_str()).unwrap_or("");
            let q_time = a.messages[..at].iter().rev().find(|m| m.speaker == Speaker::Me).map(|m| m.time.as_str());
            let took = q_time.and_then(|t| minutes(t, &ans.time));
            let mut foot = vec![format!("{} answered", a.name)];
            if let Some(m) = took {
                foot.push(took_label(m));
            }
            if let Some(j) = app.answer_cost(mid).filter(|j| j.cost > 0.0) {
                foot.push(crate::spend::money(j.cost));
            }
            Some(Card {
                kicker: a.name.clone(),
                question: clean(question, QUESTION_MAX),
                lines: vec![Line { who: a.name.clone(), seed: a.seed, palette: a.palette, text: clean(&ans.text, ANSWER_MAX) }],
                foot: foot.join("  \u{b7}  "),
            })
        }
        Source::Room(room, anchor) => {
            let r = app.channels.iter().find(|r| r.id == room)?;
            let msgs = &r.messages;
            let end = anchor.and_then(|id| msgs.iter().position(|m| m.id == id)).unwrap_or(msgs.len().saturating_sub(1));
            // the question: the last thing you said at or before the anchor
            let q_at = msgs[..(end + 1).min(msgs.len())].iter().rposition(|m| m.speaker == Speaker::Me);
            let question = match q_at {
                Some(k) => msgs[k].text.clone(),
                None if !r.topic.trim().is_empty() => r.topic.clone(),
                None => format!("# {}", r.name),
            };
            let from = q_at.map_or(0, |k| k + 1);
            let replies: Vec<&crate::model::Message> = msgs[from..]
                .iter()
                .filter(|m| matches!(m.speaker, Speaker::Agent | Speaker::Peer) && matches!(m.kind, MsgKind::Text) && !m.text.trim().is_empty())
                .take(3)
                .collect();
            let lines: Vec<Line> = replies
                .iter()
                .map(|m| {
                    let a = app.agents.iter().find(|a| a.name == m.who);
                    Line { who: m.who.clone(), seed: a.map_or(0, |a| a.seed), palette: a.map_or(0, |a| a.palette), text: clean(&m.text, LINE_MAX) }
                })
                .collect();
            let mut who: Vec<&str> = lines.iter().map(|l| l.who.as_str()).collect();
            who.dedup();
            let birds = {
                let mut w = who.clone();
                w.sort();
                w.dedup();
                w.len()
            };
            let mut foot = vec![format!("{birds} agent{}", if birds == 1 { "" } else { "s" })];
            let n = msgs[from..].iter().filter(|m| matches!(m.speaker, Speaker::Agent | Speaker::Peer) && matches!(m.kind, MsgKind::Text)).count();
            foot.push(format!("{n} answer{}", if n == 1 { "" } else { "s" }));
            if let (Some(k), Some(last)) = (q_at, replies.last()) {
                if let Some(m) = minutes(&msgs[k].time, &last.time) {
                    foot.push(took_label(m));
                }
            }
            let cost: f64 = replies.iter().filter_map(|m| app.answer_cost(m.id)).map(|j| j.cost).sum();
            if cost > 0.0 {
                foot.push(crate::spend::money(cost));
            }
            Some(Card { kicker: format!("# {}", r.name.trim_start_matches('#').trim()), question: clean(&question, QUESTION_MAX), lines, foot: foot.join("  \u{b7}  ") })
        }
    }
}

/// Minutes from one "HH:MM" to another, if both read as times.
fn minutes(from: &str, to: &str) -> Option<i64> {
    let hm = |s: &str| -> Option<i64> {
        let (h, m) = s.trim().split_once(':')?;
        Some(h.trim().parse::<i64>().ok()? * 60 + m.trim().get(..2).unwrap_or(m.trim()).parse::<i64>().ok()?)
    };
    let d = hm(to)? - hm(from)?;
    Some(if d < 0 { d + 24 * 60 } else { d })
}

fn took_label(m: i64) -> String {
    match m {
        0 => "under a minute".into(),
        1 => "1 min".into(),
        m if m < 120 => format!("{m} min"),
        m => format!("{} h", m / 60),
    }
}

/// Plain words fit for a picture: no markdown marks, no code, no file
/// paths, no links, nothing that looks like a key or token. Cut at a word.
pub fn clean(text: &str, max: usize) -> String {
    // code blocks go first, whole
    let mut kept = String::new();
    let mut in_code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            if !in_code {
                kept.push_str(" [code] ");
            }
            in_code = !in_code;
            continue;
        }
        if !in_code {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    let plain = md_plain(&kept);
    let words: Vec<String> = plain
        .split_whitespace()
        .map(|w| if private(w) { "\u{2026}".to_string() } else { w.to_string() })
        .collect();
    let mut out = String::new();
    for w in words {
        // two hidden words in a row read as one
        if w == "\u{2026}" && out.ends_with('\u{2026}') {
            continue;
        }
        if out.chars().count() + w.chars().count() + 1 > max {
            out = out.trim_end_matches(|c: char| c == ',' || c == ';' || c == ':').to_string();
            out.push('\u{2026}');
            return out;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&w);
    }
    out
}

/// A word that must not go on a picture: a path, a link, an address, or
/// something that looks like a key.
fn private(word: &str) -> bool {
    let w = word.trim_matches(|c: char| "()[]{}<>\"'`,.;:!?".contains(c));
    if w.is_empty() {
        return false;
    }
    let lower = w.to_lowercase();
    let pathish = w.starts_with('/') || w.starts_with("~/") || w.starts_with("./") || w.starts_with("../") || w.contains(":\\") || w.matches('/').count() >= 2;
    let link = lower.contains("://") || lower.starts_with("www.");
    let address = w.contains('@') && w.contains('.') && !w.starts_with('@');
    let keyish = ["sk-", "sk_", "ghp_", "gho_", "github_pat_", "xox", "akia", "aiza", "pk_", "rk_", "eyj"].iter().any(|p| lower.starts_with(p))
        || (w.len() >= 24 && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_=+/".contains(c)) && w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_ascii_alphabetic()));
    let file = {
        // a file name with a folder-ish extension ("main.rs", "notes.md") is fine;
        // a home folder or a volume is not
        lower.contains("/users/") || lower.contains("/home/") || lower.contains("/volumes/")
    };
    pathish || link || address || keyish || file
}

// ------------------------------------------------------------------ drawing

/// The card's width in points; the picture is this times the screen's scale.
const W: f32 = 560.0;

/// Draw the card; returns where it is.
pub fn draw(ui: &mut Ui, card: &Card) -> Rect {
    let frame = egui::Frame::none()
        .fill(BG_PANEL())
        .stroke(Stroke::NONE)
        .rounding(egui::Rounding::same(14.0))
        .inner_margin(egui::Margin::same(26.0));
    let shown = frame.show(ui, |ui| {
        ui.set_width(W - 52.0);
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        // the birds on their wire, and where this happened
        ui.horizontal(|ui| {
            let mut seen: Vec<(u64, usize, &str)> = Vec::new();
            for l in &card.lines {
                if !seen.iter().any(|s| s.2 == l.who.as_str()) {
                    seen.push((l.seed, l.palette, &l.who));
                }
            }
            let w = (seen.len() as f32 * 40.0 + 24.0).max(80.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 44.0), Sense::hover());
            let p = ui.painter();
            let y = r.bottom() - 8.0;
            let sag = |t: f32| y + 4.0 * (std::f32::consts::PI * t).sin();
            let pts: Vec<egui::Pos2> = (0..=24).map(|k| { let t = k as f32 / 24.0; egui::pos2(r.left() + r.width() * t, sag(t)) }).collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.4_f32, crate::theme::mix(FOG(), BG_PANEL(), 0.35))));
            let n = seen.len().max(1) as f32;
            for (k, (seed, pal, _)) in seen.iter().enumerate() {
                let t = (k as f32 + 0.5) / n;
                let base = egui::pos2(r.left() + r.width() * t, sag(t));
                crate::icons::draw_avatar(p, egui::Rect::from_center_size(base - Vec2::new(0.0, 15.0), Vec2::splat(30.0)), *seed, *pal);
            }
            ui.add_space(10.0);
            ui.label(RichText::new(&card.kicker).color(FOG()).size(13.0).family(strong_family()));
        });
        ui.add_space(2.0);
        if !card.question.is_empty() {
            ui.add(egui::Label::new(RichText::new(&card.question).color(CREAM()).size(22.0).family(strong_family())).wrap());
            ui.add_space(4.0);
        }
        for l in &card.lines {
            let top = ui.cursor().top();
            ui.painter().hline(ui.max_rect().x_range(), top, Stroke::new(1.0_f32, BG_LINE()));
            egui::Frame::none().inner_margin(egui::Margin::symmetric(0.0, 10.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                    crate::icons::draw_avatar(ui.painter(), r, l.seed, l.palette);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(RichText::new(&l.who).color(CREAM()).size(14.0).family(strong_family()));
                        ui.add(egui::Label::new(RichText::new(&l.text).color(CREAM()).size(14.0)).wrap());
                    });
                });
            });
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(&card.foot).color(FOG()).size(12.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("Rookery").color(CREAM()).size(13.0).family(strong_family()).strong());
                let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                crate::icons::draw(ui.painter(), r, Icon::Perch, CREAM(), 1.2);
            });
        });
        });
    });
    shown.response.rect
}

/// The sheet: the card, and a way to keep it. Call once a frame.
pub fn sheet(ctx: &egui::Context, app: &mut App) {
    let Some(src) = OPEN.with(|o| *o.borrow()) else { return };
    // the screenshot came back: cut the card out of it, save, copy
    let pending = CAPTURE.with(|c| *c.borrow());
    if let Some(rect) = pending {
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = shot {
            let part = image.region(&rect, Some(ctx.pixels_per_point()));
            app.say(save(&part));
            close();
            return;
        }
    }
    let Some(card) = build(app, src) else {
        close();
        return;
    };
    let mut shut = false;
    egui::Area::new(egui::Id::new("card_dim")).sense(BLOCK).order(egui::Order::Middle).fixed_pos(Pos2::ZERO).show(ctx, |ui| {
        let screen = ctx.screen_rect();
        let r = ui.allocate_rect(screen, BLOCK);
        ui.painter().rect_filled(screen, 0.0, crate::theme::scrim());
        if r.clicked() {
            shut = true;
        }
    });
    egui::Area::new(egui::Id::new("card_sheet")).sense(BLOCK).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            let rect = draw(ui, &card);
            ui.add_space(12.0);
            // the buttons stay off the picture: they sit below the card
            let waiting = pending.is_some();
            ui.allocate_ui_with_layout(Vec2::new(W, 0.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                {
                    if crate::creator::primary_button(ui, if waiting { "Saving\u{2026}" } else { "Save and copy" }, !waiting).clicked() {
                        CAPTURE.with(|c| *c.borrow_mut() = Some(rect));
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot);
                    }
                    // light words on the dimmed window, so Close reads clearly
                    let c = ui.add(egui::Label::new(RichText::new("Close").color(Color32::from_gray(240)).size(ts(12.5))).sense(egui::Sense::click()).selectable(false));
                    crate::widgets::named(ui, &c, egui::WidgetType::Button, "Close", None);
                    if c.hovered() || c.has_focus() {
                        ui.painter().hline(c.rect.x_range(), c.rect.bottom() - 1.0, egui::Stroke::new(1.0_f32, Color32::from_gray(240)));
                    }
                    if c.clicked() {
                        shut = true;
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new("Saved to Downloads and copied. No file paths or keys go on it, and nothing is uploaded.").color(Color32::from_gray(225)).size(ts(11.5))).wrap());
                });
            });
        });
    });
    if shut || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close();
    }
}

/// Into Downloads as "Rookery card <date> <time>.png", and onto the clipboard.
fn save(image: &egui::ColorImage) -> String {
    let Some(home) = std::env::var_os("HOME") else { return "Couldn't find your home folder to save the card".into() };
    let dir = std::path::Path::new(&home).join("Downloads");
    let t = crate::routines::local(crate::routines::now());
    let name = format!("Rookery card {}-{:02}-{:02} {:02}.{:02}.{:02}.png", t.year + 1900, t.mon + 1, t.mday, t.hour, t.min, t.sec);
    let path = dir.join(name);
    if let Err(e) = crate::save_png(image, &path) {
        return format!("Couldn't save the card: {e}");
    }
    if crate::macmenu::copy_png(&path) {
        "Card saved to Downloads and copied: paste it anywhere".into()
    } else {
        "Card saved to Downloads".into()
    }
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_never_shows_a_path_a_link_or_a_key() {
        let t = "Done. I wrote it to /Users/david/work/notes.md and ~/secret/plan.txt, see https://example.com/x \
                 and mail me at david@example.com. Key sk-ant-api03-abcdefghijklmnop1234 works. \
                 Token ghp_ABCDEF1234567890abcdef and AKIAIOSFODNN7EXAMPLE.\n```\nrm -rf /tmp/x\n```\nThree **checks** matter.";
        let c = clean(t, 1000);
        for bad in ["/Users", "~/", "https", "example.com", "sk-ant", "ghp_", "AKIA", "rm -rf", "**", "david@"] {
            assert!(!c.contains(bad), "{bad} got onto the card: {c}");
        }
        assert!(c.contains("Three checks matter."), "{c}");
        assert!(c.contains("[code]"));
        // a handle and a plain file name are fine
        assert!(clean("Ask @wren about main.rs", 100).contains("@wren about main.rs"));
    }

    #[test]
    fn a_room_card_has_the_question_the_birds_and_how_long_it_took() {
        let mut app = App::demo();
        crate::creator::make_flock_and_room(&mut app);
        let ri = app.channels.len() - 1;
        let rid = app.channels[ri].id;
        let mut base = app.agents[0].messages.first().cloned().unwrap();
        base.attachments.clear();
        base.kind = MsgKind::Text;
        let mut say = |speaker: Speaker, who: &str, text: &str, time: &str, id: u64| {
            let mut m = base.clone();
            m.id = id;
            m.speaker = speaker;
            m.who = who.into();
            m.text = text.into();
            m.time = time.into();
            app.channels[ri].messages.push(m);
        };
        say(Speaker::Me, "You", "What should I check before merging?", "10:02", 900_001);
        say(Speaker::Agent, "Wren", "Found a good piece at /Users/me/x.md: small diffs win.", "10:04", 900_002);
        say(Speaker::Agent, "Quill", "Three checks: tests pass, one idea per PR, names say why.", "10:05", 900_003);
        say(Speaker::Agent, "Lark", "Written up as a short note.", "10:08", 900_004);
        let card = build(&app, Source::Room(rid, None)).unwrap();
        assert_eq!(card.kicker, "# first-roost");
        assert_eq!(card.question, "What should I check before merging?");
        assert_eq!(card.lines.iter().map(|l| l.who.as_str()).collect::<Vec<_>>(), ["Wren", "Quill", "Lark"]);
        assert!(!card.lines[0].text.contains("/Users"));
        assert_eq!(card.foot, "3 agents  \u{b7}  3 answers  \u{b7}  6 min");
    }

    #[test]
    fn an_answer_card_pairs_the_answer_with_your_question() {
        let app = App::demo();
        let (a, mid) = app
            .agents
            .iter()
            .find_map(|a| {
                let k = a.messages.iter().position(|m| m.speaker == Speaker::Me)?;
                let ans = a.messages[k..].iter().find(|m| m.speaker == Speaker::Agent)?;
                Some((a, ans.id))
            })
            .expect("the demo has an answered question");
        let card = build(&app, Source::Answer(a.id, mid)).unwrap();
        assert_eq!(card.kicker, a.name);
        assert!(!card.question.is_empty());
        assert_eq!(card.lines.len(), 1);
        assert!(card.foot.starts_with(&format!("{} answered", a.name)));
    }
}
