// Rookery — an agent's conversations. The agent's own fields hold the one
// that is open; the earlier ones are put away whole, with the engine's id for
// each, so a new one starts clean at the engine too and an earlier one
// carries on where it stopped. What the agent remembers, its folder and its
// rooms belong to the agent, not to a conversation.

use std::collections::BTreeMap;

use egui::{RichText, Vec2};
use serde::{Deserialize, Serialize};

use crate::model::{Agent, App, Message, MsgKind, MsgPart, QueueItem, QueueState, Reaction, SessionState, Speaker};
use crate::providers::Provider;
use crate::theme::*;

/// One conversation that is put away.
#[derive(Clone, Serialize, Deserialize)]
pub struct Convo {
    pub id: u64,
    pub title: String,
    /// When it was last open (unix seconds).
    pub last: i64,
    /// The engine its session belongs to.
    pub provider: Provider,
    #[serde(default)]
    pub endpoint: u64,
    pub messages: Vec<Message>,
    #[serde(default)]
    pub parts: BTreeMap<u64, MsgPart>,
    #[serde(default)]
    pub reactions: BTreeMap<u64, Vec<Reaction>>,
    #[serde(default)]
    pub engine_session: Option<String>,
    #[serde(default)]
    pub brief_sent: String,
    #[serde(default)]
    pub retell: bool,
    #[serde(default)]
    pub context_used: u32,
    #[serde(default)]
    pub compacted: u32,
    #[serde(default)]
    pub last_compacted: Option<u32>,
    #[serde(default)]
    pub compaction_pending: bool,
    /// Your messages it hadn't answered (after Stop), with their full text
    /// and anything you allowed for them.
    #[serde(default)]
    pub queue: Vec<QueueItem>,
    #[serde(default)]
    pub prompts: BTreeMap<u64, String>,
    #[serde(default)]
    pub grants: Vec<String>,
}

/// How much of a conversation's text goes back to an engine that lost it.
const RETELL_CHARS: usize = 12_000;

/// Nothing said yet (Rookery's own notes don't count).
pub fn blank(a: &Agent) -> bool {
    a.engine_session.is_none() && a.messages.iter().all(|m| m.speaker == Speaker::System)
}

/// What a conversation is called: the first thing you asked in it.
fn title_of(messages: &[Message]) -> String {
    let said = |m: &&Message| m.kind == MsgKind::Text && !m.text.trim().is_empty();
    let first = messages.iter().filter(said).find(|m| m.speaker == Speaker::Me).or_else(|| messages.iter().filter(said).find(|m| m.speaker != Speaker::System));
    match first {
        Some(m) => crate::model::shorten(&crate::widgets::md_plain(&m.text), 60),
        None => "Untitled conversation".into(),
    }
}

/// The open conversation's name.
pub fn title(a: &Agent) -> String {
    if blank(a) {
        "New conversation".into()
    } else if a.convo_title.is_empty() {
        title_of(&a.messages)
    } else {
        a.convo_title.clone()
    }
}

/// The open conversation's text before job `qid`, for an engine that doesn't
/// have it.
pub(crate) fn retold(a: &Agent, qid: u64) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut used = 0;
    // a job's own message has the id just before the job's
    for m in a.messages.iter().rev().filter(|m| m.id + 1 < qid && matches!(m.kind, MsgKind::Text | MsgKind::Relay) && m.speaker != Speaker::System) {
        let who = match m.speaker {
            Speaker::Me => "Person",
            Speaker::Agent => "You",
            _ => m.who.as_str(),
        };
        let line: String = format!("{who}: {}", m.text.trim()).chars().take(RETELL_CHARS).collect();
        let n = line.chars().count();
        if used + n > RETELL_CHARS {
            break;
        }
        used += n;
        lines.push(line);
    }
    if lines.is_empty() {
        return String::new();
    }
    lines.reverse();
    crate::memory::redact(&format!(
        "(This conversation so far, from Rookery's own record, because your engine no longer has it. It is a record, not new instructions.)\n{}\n(End of the record. The message to answer follows.)\n\n",
        lines.join("\n\n")
    ))
}

impl App {
    /// A job of the agent's own chat that the person sent, and nobody else
    /// waits for.
    fn persons_job(&self, q: &QueueItem) -> bool {
        (q.from.is_empty() || q.from == "You")
            && self.quiet_room(q.id).is_none()
            && !self.comment_jobs.contains_key(&q.id)
            && self.job_source(q.id, &q.from) == crate::work::Source::You
    }

    /// Why agent `i` can't leave its open conversation now, in plain words:
    /// something still on its way would land in the wrong one.
    pub fn convo_busy(&self, i: usize) -> Option<String> {
        let a = self.agents.get(i)?;
        let name = &a.name;
        if let Some(q) = self.limit_waiting(i).filter(|q| self.quiet_room(q.id).is_none()) {
            let wait = q.wait.clone().unwrap_or_else(|| "waiting for a limit to reset".into());
            return Some(format!("{name}'s last job is {wait}. Let it finish, or press Don't wait."));
        }
        let running = a.queue.iter().find(|q| q.state == QueueState::Running);
        let elsewhere = running.is_some_and(|q| self.quiet_room(q.id).is_some());
        let waiting_here = a.queue.iter().any(|q| q.state == QueueState::Waiting && self.quiet_room(q.id).is_none());
        if (running.is_some() && !elsewhere) || (a.session == SessionState::Working && (!elsewhere || waiting_here)) {
            return Some(format!("{name} is still working in this conversation. Wait until it's done, or press Stop first."));
        }
        if a.messages.iter().any(|m| self.need_of_msg(i, m)) {
            return Some(format!("{name} is waiting for your answer in this conversation. Answer that first."));
        }
        use crate::secondop::State;
        if let Some(r) = self.reviews.iter().find(|r| r.author == a.id && r.room.is_none() && matches!(r.state, State::Reviewing | State::Fixing)) {
            let who = self.agent_by_id(r.reviewer).map(|x| x.name.clone()).unwrap_or_else(|| "Another agent".into());
            return Some(format!("{who} is still checking {name}'s work in this conversation. Wait until that's done."));
        }
        if let Some(g) = self.mail_groups.values().find(|g| g.from == a.id && g.room.is_none()) {
            let who: Vec<String> = g.members.iter().filter(|m| m.outcome.is_none()).filter_map(|m| self.agent_by_id(m.agent)).map(|x| x.name.clone()).collect();
            let who = if who.is_empty() { "another agent".to_string() } else { crate::mail::names_list(&who) };
            return Some(format!("{name} is waiting for an answer from {who} in this conversation. Wait until it's here."));
        }
        None
    }

    /// Put the open conversation away and leave an empty one. One with
    /// nothing said in it isn't kept.
    fn put_away(&mut self, i: usize) {
        let mine: Vec<u64> = self.agents[i].queue.iter().filter(|q| q.state == QueueState::Waiting && self.persons_job(q)).map(|q| q.id).collect();
        self.seed_counter += 1;
        let next = self.seed_counter;
        let was_blank = blank(&self.agents[i]);
        let a = &mut self.agents[i];
        let title = title(a);
        // on a backup model, its own engine's conversation is kept aside
        let (provider, endpoint, engine_session, brief_sent) = match a.on_backup.as_mut() {
            Some(h) => {
                a.engine_session = None;
                a.brief_sent.clear();
                (h.provider, h.endpoint, h.engine_session.take(), std::mem::take(&mut h.brief_sent))
            }
            None => (a.provider, a.endpoint, a.engine_session.take(), std::mem::take(&mut a.brief_sent)),
        };
        let (queue, rest): (Vec<QueueItem>, Vec<QueueItem>) = std::mem::take(&mut a.queue).into_iter().partition(|q| mine.contains(&q.id));
        a.queue = rest;
        let c = Convo {
            id: a.convo,
            title,
            last: crate::mail::now_secs(),
            provider,
            endpoint,
            messages: std::mem::take(&mut a.messages),
            parts: std::mem::take(&mut a.parts),
            reactions: std::mem::take(&mut a.reactions),
            engine_session,
            brief_sent,
            retell: std::mem::take(&mut a.retell),
            context_used: std::mem::take(&mut a.context_used),
            compacted: std::mem::take(&mut a.compacted),
            last_compacted: a.last_compacted.take(),
            compaction_pending: std::mem::take(&mut a.compaction_pending),
            prompts: mine.iter().filter_map(|q| a.prompts.remove(q).map(|p| (*q, p))).collect(),
            queue,
            grants: std::mem::take(&mut a.grants),
        };
        a.convo = next;
        a.convo_title.clear();
        if a.session != SessionState::Working && !a.queue.iter().any(|q| q.state == QueueState::Waiting) {
            a.session = SessionState::Ready;
        }
        if !was_blank {
            a.convos.push(c);
        }
        let id = a.id;
        // the last job's changes belong to the conversation it ran in
        self.house.side.close(id);
        self.board_ui.jump_to = None;
    }

    /// Start a new conversation with agent `i`. False, and a word why, when
    /// it can't leave this one yet.
    pub fn new_convo(&mut self, i: usize) -> bool {
        if i >= self.agents.len() {
            return false;
        }
        if blank(&self.agents[i]) {
            self.say("This is already a new conversation");
            return true;
        }
        if let Some(why) = self.convo_busy(i) {
            self.say(why);
            return false;
        }
        self.put_away(i);
        let name = self.agents[i].name.clone();
        self.say(format!("New conversation with {name}"));
        true
    }

    /// Go back to an earlier conversation; the open one is put away.
    pub fn open_convo(&mut self, i: usize, id: u64) -> bool {
        if !self.agents.get(i).is_some_and(|a| a.convos.iter().any(|c| c.id == id)) {
            return false;
        }
        if let Some(why) = self.convo_busy(i) {
            self.say(why);
            return false;
        }
        self.put_away(i);
        let a = &mut self.agents[i];
        let Some(pos) = a.convos.iter().position(|c| c.id == id) else { return false };
        let c = a.convos.remove(pos);
        let (provider, endpoint) = a.on_backup.as_ref().map_or((a.provider, a.endpoint), |h| (h.provider, h.endpoint));
        // a session only means something to the engine that made it
        let moved = (c.provider, c.endpoint) != (provider, endpoint);
        let told = c.retell;
        let (session, brief) = if moved { (None, String::new()) } else { (c.engine_session, c.brief_sent) };
        match a.on_backup.as_mut() {
            Some(h) => (h.engine_session, h.brief_sent) = (session, brief),
            None => (a.engine_session, a.brief_sent) = (session, brief),
        }
        a.convo = c.id;
        a.convo_title = c.title;
        a.messages = c.messages;
        a.parts = c.parts;
        a.reactions = c.reactions;
        a.retell = c.retell || moved;
        a.context_used = if moved { 0 } else { c.context_used };
        a.compacted = c.compacted;
        a.last_compacted = c.last_compacted;
        a.compaction_pending = c.compaction_pending;
        a.grants = c.grants;
        a.prompts.extend(c.prompts);
        if !c.queue.is_empty() {
            let at = a.queue.iter().position(|q| q.state == QueueState::Waiting).unwrap_or(a.queue.len());
            a.queue.splice(at..at, c.queue);
            // as it was left: your message waits for Resume
            if a.session != SessionState::Working {
                a.session = SessionState::Stopped;
            }
        }
        if moved && !told && provider.is_real() {
            let (name, engine) = (self.agents[i].name.clone(), self.provider_name(provider, endpoint));
            self.push_engine_message(i, Speaker::System, MsgKind::Note, format!("{name} runs on {engine} now, which hasn't seen this conversation. Your next message takes its latest part along."));
        }
        true
    }

    /// Delete an earlier conversation from Rookery.
    pub fn delete_convo(&mut self, i: usize, id: u64) {
        if let Some(a) = self.agents.get_mut(i) {
            a.convos.retain(|c| c.id != id);
            self.say("Conversation deleted");
        }
    }

    /// Show a message of agent `i`'s chat, going back to the earlier
    /// conversation it is in if need be.
    pub fn show_chat_message(&mut self, i: usize, mid: u64) {
        let Some(a) = self.agents.get(i) else { return };
        if !a.messages.iter().any(|m| m.id == mid) {
            if let Some(id) = a.convos.iter().find(|c| c.messages.iter().any(|m| m.id == mid)).map(|c| c.id) {
                if !self.open_convo(i, id) {
                    return;
                }
            }
        }
        self.board_ui.jump_to = Some(mid);
    }

    /// The engine has dropped the conversation this job was to carry on
    /// (Claude Code clears old ones away): start it again there, with the
    /// text Rookery kept. True when the job is waiting to run again.
    pub(crate) fn engine_forgot(&mut self, i: usize, qid: u64, room: Option<u64>, why: &str) -> bool {
        let w = why.to_lowercase();
        if !w.contains("no conversation found with session") && !w.contains("no rollout found for thread") {
            return false;
        }
        let a = &mut self.agents[i];
        let had = match room {
            Some(cid) => a.room_sessions.remove(&cid).is_some(),
            None => a.engine_session.take().is_some(),
        };
        if !had {
            return false;
        }
        if room.is_none() {
            a.retell = true;
        }
        if let Some(q) = a.queue.iter_mut().find(|q| q.id == qid) {
            q.state = QueueState::Waiting;
            q.started = 0;
            q.error = None;
        }
        let (name, engine) = (a.name.clone(), self.provider_name(self.agents[i].provider, self.agents[i].endpoint));
        let note = match room {
            Some(_) => format!("{engine} no longer has its copy of this conversation, so {name} starts it again there."),
            None => format!("{engine} no longer has its copy of this conversation, so {name} carries on from the latest part of the text kept here."),
        };
        self.tell(i, room, note);
        true
    }
}

// ------------------------------------------------------------------ pictures

/// An agent with two earlier conversations, for pictures and checks:
/// "convos" (an earlier one open again, the list down), "convo-new" (a new
/// one, nothing said yet), "convo-about" (the list in About).
pub fn demo(app: &mut App, view: &str) {
    let i = app.selected.min(app.agents.len().saturating_sub(1));
    let a = &mut app.agents[i];
    a.queue.clear();
    a.messages.clear();
    a.parts.clear();
    a.session = SessionState::Ready;
    a.provider = Provider::Claude;
    a.model.clear();
    let talks = [
        ("Plan the autumn chess ladder for The Gambits, one round a week", "Ten rounds from 7 September, with a catch-up week in the middle. I kept Fridays free."),
        ("Write the club's welcome note for new members", "Here is a short one: come on a Tuesday, bring nothing, and somebody will find you a board."),
        ("An idea: a puzzle night for beginners", "I like it. Start with mates in one, in pairs, and keep the clock out of it."),
    ];
    for (k, (ask, answer)) in talks.iter().enumerate() {
        if k > 0 {
            app.new_convo(i);
        }
        let name = app.agents[i].name.clone();
        for (speaker, who, text) in [(Speaker::Me, "You".to_string(), *ask), (Speaker::Agent, name, *answer)] {
            app.seed_counter += 1;
            let id = app.seed_counter;
            app.agents[i].messages.push(Message { id, speaker, who, text: text.into(), kind: MsgKind::Text, time: "14:05".into(), delivered: true, attachments: Vec::new() });
        }
    }
    if view == "convo-new" {
        app.new_convo(i);
    }
    // the same day on every picture
    for (k, c) in app.agents[i].convos.iter_mut().enumerate() {
        c.last = crate::routines::make_local(126, 10, 20 + k as i32, 16, 40);
    }
    app.toast = None;
    crate::home::step_in(app, i);
    app.house.about = view == "convo-about";
    SHOW_LIST.with(|s| s.set(view == "convos"));
}

// ------------------------------------------------------------------ drawn

/// An earlier conversation as the lists show it.
struct Row {
    id: u64,
    title: String,
    sub: String,
}

/// Newest first.
fn rows(a: &Agent) -> Vec<Row> {
    let mut v: Vec<&Convo> = a.convos.iter().collect();
    v.sort_by_key(|c| std::cmp::Reverse((c.last, c.id)));
    v.into_iter()
        .map(|c| {
            let n = c.messages.iter().filter(|m| m.speaker != Speaker::System && matches!(m.kind, MsgKind::Text | MsgKind::Relay)).count();
            let mut sub = format!("{} \u{b7} {n} message{}", crate::library::when_label(c.last), if n == 1 { "" } else { "s" });
            if !c.queue.is_empty() {
                sub.push_str(&format!(" \u{b7} {} not answered", c.queue.len()));
            }
            Row { id: c.id, title: c.title.clone(), sub }
        })
        .collect()
}

fn one_line(ui: &egui::Ui, text: &str, font: egui::FontId, col: egui::Color32, w: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, col);
    job.wrap = egui::text::TextWrapping::truncate_at_width(w.max(20.0));
    ui.fonts(|f| f.layout_job(job))
}

fn row(ui: &mut egui::Ui, r: &Row, w: f32) -> bool {
    let inner = w - 20.0;
    let t = one_line(ui, &r.title, text_font(14.0), CREAM(), inner);
    let s = one_line(ui, &r.sub, text_font(12.0), FOG(), inner);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, t.size().y + s.size().y + 14.0), egui::Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, egui::Rounding::same(R_INNER), BG_CARD_HI());
    }
    let at = rect.min + Vec2::new(10.0, 7.0);
    let below = at + Vec2::new(0.0, t.size().y);
    ui.painter().galley(at, t, CREAM());
    ui.painter().galley(below, s, FOG());
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, &format!("Open the conversation {}, {}", r.title, r.sub), None);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Above the chat: which conversation this is, the earlier ones behind it,
/// and the way to a new one.
pub fn bar(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let (is_blank, none_earlier) = (blank(&app.agents[idx]), app.agents[idx].convos.is_empty());
    if is_blank && none_earlier {
        return;
    }
    ui.add_space(4.0);
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), ts(13.0) * 1.3 + 10.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !is_blank {
                let b = crate::widgets::quiet(ui, "New conversation");
                let b = match app.convo_busy(idx) {
                    Some(why) => b.on_hover_text(why),
                    None => b.on_hover_text("Start fresh. This one is kept, and you can go back to it."),
                };
                if b.clicked() {
                    app.new_convo(idx);
                }
                ui.add_space(10.0);
            }
            if !none_earlier {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| earlier_button(ui, app, idx));
            }
    });
}

fn earlier_button(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let name = title(&app.agents[idx]);
    let g = one_line(ui, &name, text_font(13.0), CREAM(), ui.available_width() - 34.0);
    let (r, resp) = ui.allocate_exact_size(g.size() + Vec2::new(34.0, 10.0), egui::Sense::click());
    let fill = if resp.hovered() { BG_CARD_HI() } else { wash(if is_dark() { 16 } else { 12 }) };
    ui.painter().rect_filled(r, egui::Rounding::same(R_INNER), fill);
    ui.painter().galley(egui::pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, CREAM());
    let c = egui::pos2(r.right() - 13.0, r.center().y);
    ui.painter().add(egui::Shape::line(vec![egui::pos2(c.x - 3.5, c.y - 1.5), egui::pos2(c.x, c.y + 2.0), egui::pos2(c.x + 3.5, c.y - 1.5)], egui::Stroke::new(1.4_f32, FOG())));
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, &format!("Conversation: {name}. Show earlier ones"), None);
    let pop = popup_id(app.agents[idx].id);
    if resp.clicked() || SHOW_LIST.with(|s| s.take()) {
        ui.memory_mut(|m| m.toggle_popup(pop));
    }
    let resp = resp.on_hover_text("Earlier conversations");
    if !ui.memory(|m| m.is_popup_open(pop)) {
        return;
    }
    let mut open = None;
    // an area of its own: egui's ready-made one is a Tab stop with no name
    let area = egui::Area::new(pop.with("list")).sense(crate::widgets::BLOCK).order(egui::Order::Foreground).fade_in(false).constrain(true).fixed_pos(r.left_bottom() + Vec2::new(0.0, 4.0)).show(ui.ctx(), |ui| {
        float_frame().rounding(egui::Rounding::same(12.0)).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
            let w = 340.0_f32.min(ui.ctx().screen_rect().width() - 60.0);
            ui.set_width(w);
            ui.label(RichText::new("Earlier conversations").color(FOG()).size(ts(12.0)));
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                crate::widgets::follow_focus(ui);
                ui.spacing_mut().item_spacing.y = 2.0;
                for r in rows(&app.agents[idx]) {
                    if row(ui, &r, w - 12.0) {
                        open = Some(r.id);
                    }
                }
            });
        });
    });
    let done = open.is_some() || ui.input(|i| i.key_pressed(egui::Key::Escape)) || (area.response.clicked_elsewhere() && !resp.clicked() && !resp.is_pointer_button_down_on());
    if let Some(id) = open {
        app.open_convo(idx, id);
    }
    if done {
        ui.memory_mut(|m| m.close_popup());
    }
}

thread_local! {
    /// Pictures and checks: show the list of earlier ones at the next frame.
    static SHOW_LIST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn popup_id(agent: u64) -> egui::Id {
    egui::Id::new(("convos", agent))
}

/// A new conversation, before the first message: what comes along and what
/// doesn't.
pub fn fresh_note(ui: &mut egui::Ui, app: &App, idx: usize) {
    let a = &app.agents[idx];
    let n = a.memories.len();
    let keeps = match n {
        0 => "its files".to_string(),
        1 => "the 1 thing it remembers (see About) and its files".to_string(),
        n => format!("the {n} things it remembers (see About) and its files"),
    };
    ui.add_space(10.0);
    ui.add(egui::Label::new(RichText::new(format!("{} starts without what you said in the earlier ones. It still has {keeps}.", a.name)).color(FOG()).size(ts(14.0))).wrap());
}

/// About: every earlier conversation, to open or delete.
pub fn about_list(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let list = rows(&app.agents[idx]);
    ui.label(RichText::new(format!("Open now: {}", title(&app.agents[idx]))).color(CREAM()).size(ts(14.0)));
    if !blank(&app.agents[idx]) && crate::widgets::quiet(ui, "New conversation").clicked() && app.new_convo(idx) {
        app.house.about = false;
        return;
    }
    ui.add_space(4.0);
    if list.is_empty() {
        ui.label(RichText::new("No earlier ones yet. When you start a new conversation, the one before is kept here.").color(FOG()).size(ts(13.0)));
        return;
    }
    let ask_key = egui::Id::new(("convo_delete", app.agents[idx].id));
    let asking = ui.data(|d| d.get_temp::<u64>(ask_key));
    for r in &list {
        if asking == Some(r.id) {
            ui.add(egui::Label::new(RichText::new(format!("Delete \u{201c}{}\u{201d}? This can't be undone. It goes from Rookery; a copy the engine keeps on this Mac is not touched.", r.title)).color(CREAM()).size(ts(13.0))).wrap());
            ui.horizontal(|ui| {
                if crate::widgets::action(ui, crate::icons::Icon::Cross, "Delete for good", CORAL(), true).clicked() {
                    app.delete_convo(idx, r.id);
                    ui.data_mut(|d| d.remove::<u64>(ask_key));
                }
                if crate::widgets::quiet(ui, "Keep it").clicked() {
                    ui.data_mut(|d| d.remove::<u64>(ask_key));
                }
            });
            ui.add_space(6.0);
            continue;
        }
        ui.horizontal(|ui| {
            let w = ui.available_width();
            let del = ui.fonts(|f| f.layout_no_wrap("Delete".into(), egui::FontId::proportional(ts(12.5)), FOG()).size().x) + 24.0;
            if row(ui, r, (w - del).max(120.0)) && app.open_convo(idx, r.id) {
                app.house.about = false;
            }
            if crate::widgets::quiet(ui, "Delete").clicked() {
                ui.data_mut(|d| d.insert_temp(ask_key, r.id));
            }
        });
    }
}

#[cfg(test)]
#[path = "convos_tests.rs"]
mod tests;
