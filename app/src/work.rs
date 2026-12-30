// Rookery — the Work page: every job, across every agent and room, on one
// board you can act on.
//
// Five columns, all built from state that already exists (nothing here is a
// copy that could drift):
//   Needs you  every approval, question, sign-in, browser site and spending
//              hold waiting on the person, answerable right on the card
//   Ideas      room Board notes in Ideas and Next, tagged with their room
//   Queued     agents' waiting jobs, in their order
//   Working    running jobs, with what they're doing now
//   Done       today's finished and failed jobs, and notes they finished
//
// Dragging does real things: reorder an agent's queue, hand a job (or a note)
// to another agent by dropping it on its face, and drag a running job back
// to Queued to stop it and put it at the front (after a confirmation).

use egui::{Align, Color32, Layout, Rect, RichText, Sense, Stroke, Vec2};

use crate::icons::{draw, draw_avatar, Icon};
use crate::model::{App, ApprovalState, MsgKind, MsgPart, QueueState, SessionState, Tab_};
use crate::theme::*;
use crate::widgets::*;

// ------------------------------------------------------------------ data

/// What waits on the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedKind {
    Approval,
    Question,
    SignIn,
    Site,
    Limit,
    Stuck,
}

impl NeedKind {
    pub fn label(self) -> &'static str {
        match self {
            NeedKind::Approval => "Wants your OK",
            NeedKind::Question => "Asks you",
            NeedKind::SignIn => "Needs you to sign in",
            NeedKind::Site => "Wants to open a site",
            NeedKind::Limit => "At its daily limit",
            NeedKind::Stuck => "Going in circles",
        }
    }
    fn tint(self) -> Color32 {
        match self {
            // everything here needs the person: the one orange
            _ => EMBER(),
        }
    }
    fn icon(self) -> Icon {
        match self {
            NeedKind::Approval => Icon::Check,
            NeedKind::Question => Icon::Bell,
            NeedKind::SignIn | NeedKind::Site => Icon::Viewfinder,
            NeedKind::Limit => Icon::Gauge,
            NeedKind::Stuck => Icon::Pause,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Need {
    pub agent: usize,
    pub msg: u64,
    pub kind: NeedKind,
    pub text: String,
}

/// Where a job came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Source {
    #[default]
    Any,
    You,
    Routine,
    Workflow,
    Room,
    Agent,
}

impl Source {
    pub const ALL: [Source; 6] = [Source::Any, Source::You, Source::Routine, Source::Workflow, Source::Room, Source::Agent];
    pub fn label(self) -> &'static str {
        match self {
            Source::Any => "Any source",
            Source::You => "From you",
            Source::Routine => "Routines",
            Source::Workflow => "Workflows",
            Source::Room => "Rooms",
            Source::Agent => "Other agents",
        }
    }
}

/// Something being dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drag {
    Job { agent: u64, qid: u64 },
    Running { agent: u64 },
    Note { room: u64, note: u64 },
}

/// A question waiting for a yes, shown on the board itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    /// Stop this agent and put its running job back at the front.
    Stop(u64),
    /// Cancel this queued job.
    Cancel(u64, u64),
}

/// The page's own state; not saved.
#[derive(Default)]
pub struct WorkUi {
    /// Only these agents (empty: all).
    pub agents: Vec<u64>,
    pub room: Option<u64>,
    pub source: Source,
    /// Only the Needs you column.
    pub mine_only: bool,
    /// The card the keyboard is on: (column, row).
    pub focus: Option<(usize, usize)>,
    pub confirm: Option<Confirm>,
    /// A note dropped on Queued: which agent should take it?
    pub pick_for: Option<(u64, u64)>,
}

/// A card on the board, as the keyboard sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CardRef {
    Need(usize, u64),
    Note(u64, u64),
    Job(usize, u64),
}

#[cfg(test)]
thread_local! {
    /// Where things were drawn last frame, for the drag tests.
    pub static SPOTS: std::cell::RefCell<Vec<(String, Rect)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// For layout tests of other screens: record where something was drawn.
pub fn spot_pub(name: String, r: Rect) {
    spot(name, r)
}

fn spot(_name: String, _r: Rect) {
    #[cfg(test)]
    SPOTS.with(|s| s.borrow_mut().push((_name, _r)));
}

/// The local calendar day of a unix time.
pub fn day_of(secs: i64) -> i64 {
    let t = crate::routines::local(secs);
    crate::spend::days_from_civil(1900 + t.year as i64, t.mon as i64 + 1, t.mday as i64)
}

impl App {
    /// Every card waiting on the person, newest first.
    pub fn needs(&self) -> Vec<Need> {
        let mut v = Vec::new();
        for (i, a) in self.agents.iter().enumerate() {
            if a.archived {
                continue;
            }
            v.extend(a.messages.iter().filter_map(|m| self.need_of(i, m)));
        }
        v.sort_by(|a, b| b.msg.cmp(&a.msg));
        v
    }

    /// One message's card, if it is waiting on the person (a lookup by id,
    /// so drawing a card never reads every chat again).
    pub fn need_for(&self, i: usize, msg: u64) -> Option<Need> {
        let a = self.agents.get(i)?;
        if a.archived {
            return None;
        }
        let m = a.messages.iter().rev().find(|m| m.id == msg)?;
        self.need_of(i, m)
    }

    pub(crate) fn need_of_msg(&self, i: usize, m: &crate::model::Message) -> bool {
        self.need_of(i, m).is_some()
    }

    fn need_of(&self, i: usize, m: &crate::model::Message) -> Option<Need> {
        // most messages are plain text: skip them before any lookup
        if !matches!(m.kind, MsgKind::Approval | MsgKind::Question | MsgKind::BrowserAsk | MsgKind::Limit | MsgKind::Stuck) {
            return None;
        }
        let a = &self.agents[i];
        let kind = match (m.kind, a.parts.get(&m.id)) {
            (MsgKind::Approval, Some(MsgPart::Approval(ap))) if ap.state == ApprovalState::Pending => NeedKind::Approval,
            (MsgKind::Question, Some(MsgPart::Question(q))) if q.chosen.is_none() => NeedKind::Question,
            (MsgKind::BrowserAsk, Some(MsgPart::BrowserAsk(b))) if b.outcome.is_none() => {
                if b.kind == crate::browsing::AskKind::SignIn { NeedKind::SignIn } else { NeedKind::Site }
            }
            (MsgKind::Limit, Some(MsgPart::Limit(c))) if c.answered.is_none() && a.limit.held_day.is_some() => NeedKind::Limit,
            (MsgKind::Stuck, Some(MsgPart::Stuck(c))) if c.answered.is_none() => NeedKind::Stuck,
            _ => return None,
        };
        let text = match a.parts.get(&m.id) {
            Some(MsgPart::Approval(ap)) => format!("{}: {}", ap.action, ap.detail),
            Some(MsgPart::Question(q)) => q.prompt.clone(),
            _ => m.text.clone(),
        };
        Some(Need { agent: i, msg: m.id, kind, text })
    }

    /// The room an agent's card belongs to: the room of the job it is running.
    pub fn need_room(&self, i: usize) -> Option<u64> {
        let q = self.agents.get(i)?.queue.iter().find(|q| q.state == QueueState::Running)?;
        self.work_job_room(q.id)
    }

    pub fn needs_count(&self) -> usize {
        self.needs().len()
    }

    /// Where a job came from.
    pub fn job_source(&self, qid: u64, from: &str) -> Source {
        if self.room_jobs.contains_key(&qid) || self.board_job(qid).is_some() {
            Source::Room
        } else if self.mail_jobs.contains_key(&qid) {
            Source::Agent
        } else if self.flow_jobs.contains_key(&qid) {
            Source::Workflow
        } else if from.starts_with("Routine") {
            Source::Routine
        } else if from.is_empty() || from == "You" {
            Source::You
        } else if self.agents.iter().any(|a| a.name == from) {
            Source::Agent
        } else {
            Source::You
        }
    }

    /// The room a job belongs to, if any.
    pub fn work_job_room(&self, qid: u64) -> Option<u64> {
        self.room_jobs.get(&qid).map(|r| r.0).or_else(|| self.mail_jobs.get(&qid).and_then(|m| m.room)).or_else(|| self.board_job(qid).map(|(c, _)| c))
    }

    /// The Board note a job is working on: (room id, note id).
    pub fn board_job(&self, qid: u64) -> Option<(u64, u64)> {
        self.channels.iter().find_map(|c| c.board.iter().find(|n| n.handoff.as_ref().is_some_and(|h| h.qid == qid)).map(|n| (c.id, n.id)))
    }

    /// Why a job can't move to another agent, if it can't.
    pub fn why_stays(&self, idx: usize, qid: u64) -> Option<String> {
        let a = &self.agents[idx];
        let q = a.queue.iter().find(|q| q.id == qid)?;
        if q.state != QueueState::Waiting {
            return Some("Only a job still waiting in line can move.".into());
        }
        if self.board_job(qid).is_some() {
            return Some("This job works on a Board note: hand over the note instead.".into());
        }
        if self.room_jobs.contains_key(&qid) || self.mail_jobs.contains_key(&qid) || self.flow_jobs.contains_key(&qid) {
            return Some(format!("A room, a workflow or another agent is waiting for {}'s answer to this, so it stays with {}.", a.name, a.name));
        }
        None
    }

    /// Hand a waiting job to another agent: it leaves A's queue and joins
    /// B's, with a note in both chats.
    pub fn work_hand_over(&mut self, from: usize, qid: u64, to: usize) -> Result<(), String> {
        if from == to {
            return Ok(());
        }
        if let Some(why) = self.why_stays(from, qid) {
            return Err(why);
        }
        let (task, who) = {
            let a = &self.agents[from];
            let q = a.queue.iter().find(|q| q.id == qid).ok_or("That job is gone.")?;
            (a.prompts.get(&qid).cloned().unwrap_or_else(|| q.text.clone()), if q.from.is_empty() { "You".to_string() } else { q.from.clone() })
        };
        let (a_name, b_name, b_id) = (self.agents[from].name.clone(), self.agents[to].name.clone(), self.agents[to].id);
        self.enqueue_task(b_id, &task, &who)?;
        let a = &mut self.agents[from];
        a.queue.retain(|q| q.id != qid);
        a.prompts.remove(&qid);
        let short = crate::model::shorten(&task, 60);
        self.push_engine_message(from, crate::model::Speaker::System, MsgKind::Note, format!("You handed \u{201c}{short}\u{201d} to {b_name}."));
        self.push_engine_message(to, crate::model::Speaker::System, MsgKind::Note, format!("You handed this over from {a_name}."));
        self.say(format!("Handed to {b_name}"));
        Ok(())
    }

    /// Move a waiting job to just before another of the same agent's
    /// waiting jobs (None: to the end of the line).
    pub fn work_reorder(&mut self, idx: usize, qid: u64, before: Option<u64>) {
        let q = &mut self.agents[idx].queue;
        let Some(pos) = q.iter().position(|x| x.id == qid && x.state == QueueState::Waiting) else { return };
        if before == Some(qid) {
            return;
        }
        let item = q.remove(pos);
        let at = match before.and_then(|b| q.iter().position(|x| x.id == b)) {
            Some(p) => p,
            None => q.len(),
        };
        q.insert(at, item);
    }

    /// Stop an agent and put its running job back at the front.
    pub fn work_stop(&mut self, agent_id: u64) {
        let Some(idx) = self.agents.iter().position(|a| a.id == agent_id) else { return };
        let keep = self.selected;
        self.selected = idx;
        self.stop_agent();
        self.selected = keep;
    }

    /// Cancel a waiting job.
    pub fn work_cancel(&mut self, agent_id: u64, qid: u64) {
        let Some(idx) = self.agents.iter().position(|a| a.id == agent_id) else { return };
        let a = &mut self.agents[idx];
        let Some(q) = a.queue.iter().find(|q| q.id == qid && q.state == QueueState::Waiting) else { return };
        if q.limit_until > 0 {
            // it already ran: whoever waits for it must hear that it ended
            return self.limit_give_up(idx, qid);
        }
        let short = crate::model::shorten(&q.text, 60);
        a.queue.retain(|q| q.id != qid);
        a.prompts.remove(&qid);
        self.push_engine_message(idx, crate::model::Speaker::System, MsgKind::Note, format!("You cancelled \u{201c}{short}\u{201d} before it ran."));
        self.say("Job cancelled");
    }

    /// Run a failed job again, as a new job in the same agent's queue.
    pub fn work_retry(&mut self, idx: usize, qid: u64) -> Result<(), String> {
        let a = &self.agents[idx];
        let q = a.queue.iter().find(|q| q.id == qid && q.error.is_some()).ok_or("That job is gone.")?;
        let task = a.prompts.get(&qid).cloned().unwrap_or_else(|| q.text.clone());
        let who = if q.from.is_empty() { "You".to_string() } else { q.from.clone() };
        let id = a.id;
        self.enqueue_task(id, &task, &who)?;
        let a = &mut self.agents[idx];
        a.queue.retain(|q| q.id != qid);
        a.prompts.remove(&qid);
        self.say("Trying again");
        Ok(())
    }

    /// Hand a Board note to an agent, the way the room's Board does.
    pub fn work_note_to(&mut self, room: u64, note: u64, agent_id: u64) -> Result<u64, String> {
        let ci = self.channels.iter().position(|c| c.id == room).ok_or("That room is gone.")?;
        self.board_hand_off(ci, note, agent_id)
    }

    /// Open the chat this card belongs to.
    pub fn work_open(&mut self, card: CardRef) {
        match card {
            CardRef::Need(i, _) | CardRef::Job(i, _) => {
                if i < self.agents.len() {
                    self.selected = i;
                    self.agents[i].unread = 0;
                    self.tab = Tab_::Agents;
                }
            }
            CardRef::Note(room, _) => {
                if let Some(ci) = self.channels.iter().position(|c| c.id == room) {
                    self.selected_channel = ci;
                    self.tab = Tab_::Channels;
                }
            }
        }
    }

    /// The board's cards, column by column, after the filters.
    pub fn work_columns(&self) -> [Vec<CardRef>; 5] {
        let f = &self.work;
        let agent_ok = |i: usize| f.agents.is_empty() || f.agents.contains(&self.agents[i].id);
        let today = self.work_today();
        let mut cols: [Vec<CardRef>; 5] = Default::default();
        for n in self.needs() {
            // a room picked above: only what that room's work is waiting on
            let in_room = f.room.is_none() || self.need_room(n.agent) == f.room;
            if agent_ok(n.agent) && in_room {
                cols[0].push(CardRef::Need(n.agent, n.msg));
            }
        }
        if f.mine_only {
            return cols;
        }
        for c in self.channels.iter().filter(|c| !c.archived) {
            if f.room.is_some_and(|r| r != c.id) {
                continue;
            }
            if !matches!(f.source, Source::Any | Source::Room) {
                continue;
            }
            for n in &c.board {
                let busy = n.handoff.as_ref().is_some_and(|h| matches!(self.handoff_state(h), crate::board::HandoffState::Waiting | crate::board::HandoffState::Working));
                if matches!(n.column, crate::board::Column::Ideas | crate::board::Column::Next) && !busy {
                    if f.agents.is_empty() || n.owner.as_ref().is_some_and(|o| self.agents.iter().any(|a| &a.name == o && f.agents.contains(&a.id))) {
                        cols[1].push(CardRef::Note(c.id, n.id));
                    }
                }
            }
        }
        for (i, a) in self.agents.iter().enumerate() {
            if a.archived || !agent_ok(i) {
                continue;
            }
            for q in &a.queue {
                if f.source != Source::Any && self.job_source(q.id, &q.from) != f.source {
                    continue;
                }
                if f.room.is_some() && self.work_job_room(q.id) != f.room {
                    continue;
                }
                match q.state {
                    QueueState::Waiting => cols[2].push(CardRef::Job(i, q.id)),
                    QueueState::Running => cols[3].push(CardRef::Job(i, q.id)),
                    QueueState::Done if q.ended > 0 && day_of(q.ended) == today => cols[4].push(CardRef::Job(i, q.id)),
                    QueueState::Done => {}
                }
            }
        }
        // newest finished first
        cols[4].sort_by_key(|c| match c {
            CardRef::Job(i, q) => std::cmp::Reverse(self.agents[*i].queue.iter().find(|x| x.id == *q).map(|x| x.ended).unwrap_or(0)),
            _ => std::cmp::Reverse(0),
        });
        cols
    }

    fn work_today(&self) -> i64 {
        self.cap_day()
    }
}

// ------------------------------------------------------------------ screen

const TITLES: [&str; 5] = ["Needs you", "Ideas", "Next", "Now", "Done today"];
const ABOUT: [&str; 5] = [
    "Approvals, questions, sign-ins and spending holds from every agent and room. Answer them here.",
    "Notes in Ideas and Next on your rooms' Boards. Drop one on an agent's window, or on Next, to hand it over.",
    "Jobs waiting their turn. Drag to reorder; drop on another agent's window to hand one over.",
    "What's running now. Drag one back to Queued to stop it and put it at the front.",
    "Finished and failed jobs from today, newest first.",
];
const COL_W: f32 = 264.0;
/// Needs you while nothing waits: still first, still pinned, just slim.
const NARROW: f32 = 150.0;
const GAP: f32 = 12.0;
/// The narrowest a scrolling column gets before the board scrolls sideways.
const MIN_COL: f32 = 168.0;

pub fn screen(ui: &mut egui::Ui, app: &mut App) {
    if app.agents.iter().all(|a| a.archived) {
        egui::ScrollArea::vertical().drag_to_scroll(false).id_salt("work_empty").show(ui, |ui| {
            crate::widgets::follow_focus(ui);
            // Work's own page first, then the way to get agents
            ui.add_space(4.0);
            crate::teach::work(ui);
            ui.add_space(18.0);
            crate::shell::first_run(ui, app)
        });
        return;
    }
    // the menu already says Work; the windows say who
    ui.add_space(2.0);
    // last frame's hovered card is this frame's hint; cards set the next one
    ui.ctx().data_mut(|m| {
        let next = m.get_temp::<Drag>(egui::Id::new(HINT_NEXT));
        m.remove::<Drag>(egui::Id::new(HINT_NEXT));
        match next {
            Some(d) => m.insert_temp(egui::Id::new(HINT), d),
            None => m.remove::<Drag>(egui::Id::new(HINT)),
        }
    });
    filters(ui, app);
    ui.add_space(10.0);

    let cols = app.work_columns();
    keyboard(ui, app, &cols);
    let h = ui.available_height().max(240.0);
    let w = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        // Needs you stays put on the left; the rest scroll sideways when narrow
        let first = if app.work.mine_only {
            w - 10.0
        } else if cols[0].is_empty() {
            NARROW
        } else {
            // all five columns fit the smallest window; Needs you gives way first
            COL_W.min(w * 0.22).max(NARROW)
        };
        column(ui, app, 0, &cols[0], first, h);
        if !app.work.mine_only {
            let out = egui::ScrollArea::horizontal().drag_to_scroll(false).id_salt("work_cols").auto_shrink([false, false]).max_height(h).show(ui, |ui| { crate::widgets::follow_focus(ui);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    let rest = (ui.available_width() - GAP * 3.0) / 4.0;
                    let cw = rest.max(MIN_COL).min(COL_W + 60.0);
                    for c in 1..5 {
                        column(ui, app, c, &cols[c], cw, h - 14.0);
                    }
                });
            });
            // more to the right: the edge fades, so the board reads as scrollable
            let view = out.inner_rect;
            if out.state.offset.x + view.width() < out.content_size.x - 1.0 {
                let p = ui.painter_at(view);
                let steps = 14;
                for k in 0..steps {
                    let t = k as f32 / steps as f32;
                    let x = view.right() - 36.0 + 36.0 * t;
                    let r = Rect::from_min_max(egui::pos2(x, view.top()), egui::pos2(x + 36.0 / steps as f32 + 0.5, view.bottom() - 14.0));
                    p.rect_filled(r, 0.0, tinted(BG_DEEP(), (t * t * 235.0) as u8));
                }
            }
        }
    });
}

/// The card under the pointer, before any drag: its drop targets show
/// faintly so it's clear where it can go (read a frame later).
const HINT: &str = "work_drag_hint";
const HINT_NEXT: &str = "work_drag_hint_next";

fn hint(ui: &egui::Ui, r: &egui::Response, d: Drag) {
    if r.hovered() && egui::DragAndDrop::payload::<Drag>(ui.ctx()).is_none() {
        let shown = ui.ctx().data(|m| m.get_temp::<Drag>(egui::Id::new(HINT)));
        ui.ctx().data_mut(|m| m.insert_temp(egui::Id::new(HINT_NEXT), d));
        if shown != Some(d) {
            ui.ctx().request_repaint();
        }
    }
}

/// What is being dragged, or failing that, what is hovered and could be
/// (and whether it is only hovered).
fn dragged_or_hinted(ctx: &egui::Context) -> (Option<Drag>, bool) {
    if let Some(d) = egui::DragAndDrop::payload::<Drag>(ctx) {
        return (Some(*d), false);
    }
    (ctx.data(|m| m.get_temp::<Drag>(egui::Id::new(HINT))), true)
}

fn filters(ui: &mut egui::Ui, app: &mut App) {
    let (dragging, only_hint) = dragged_or_hinted(ui.ctx());
    // the house's arched windows, one per agent: click one to show only its
    // work, or drop a job on it to hand the job over
    let (rs, idx) = crate::home::residents(app);
    let strip_h = (ui.available_height() * 0.2).clamp(110.0, 150.0);
    let n = rs.len().max(1) as f32;
    let _ = n;
    // the brick runs the full width, the windows centred in it
    let strip_w = ui.available_width();
    let (sr, _) = ui.allocate_exact_size(Vec2::new(strip_w, strip_h), Sense::hover());
    let first_on = idx.iter().position(|i| app.work.agents.len() == 1 && app.work.agents[0] == app.agents[*i].id);
    let mut c = crate::canvas::Canvas::new();
    let t = ui.input(|i| i.time) as f32;
    let keep = filter_width(ui, app) + 24.0;
    let hits = crate::house::strip(&mut c, sr, &rs, first_on, t, app.house.eve, keep);
    crate::home::paint(&ui.painter_at(sr), c);
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (r, k) in hits {
            let i = idx[k];
            let (id, name) = {
                let a = &app.agents[i];
                (a.id, a.name.clone())
            };
            let on = app.work.agents.contains(&id);
            let resp = ui.interact(r, egui::Id::new(("work_window", id)), Sense::click());
            let can_drop = match dragging.as_ref() {
                Some(Drag::Job { agent, .. }) => *agent != id,
                Some(Drag::Note { .. }) => true,
                _ => false,
            };
            let hovered_drop = can_drop && !only_hint && resp.contains_pointer();
            let p = ui.painter();
            let ring = egui::Rounding { nw: r.width() / 2.0, ne: r.width() / 2.0, sw: 4.0, se: 4.0 };
            if hovered_drop {
                p.rect_filled(r, ring, tinted(AMBER(), 60));
            }
            if on || hovered_drop || resp.has_focus() {
                p.rect_stroke(r.expand(3.0), ring, Stroke::new(3.0_f32, AMBER()));
            } else if can_drop {
                p.rect_stroke(r.expand(3.0), ring, Stroke::new(2.0_f32, tinted(AMBER(), if only_hint { 70 } else { 120 })));
            }
            spot(format!("face:{id}"), r);
            let tip = if can_drop && !only_hint { format!("Drop to hand it to {name}") } else if on { format!("Showing {name}; click to show everyone") } else { format!("Show only {name}") };
            let resp = resp.on_hover_text(tip);
            named(ui, &resp, egui::WidgetType::Button, &name, Some(on));
            if resp.clicked() {
                if on {
                    app.work.agents.retain(|x| *x != id);
                } else {
                    app.work.agents.push(id);
                }
            }
            if let Some(d) = resp.dnd_release_payload::<Drag>() {
                drop_on_agent(app, *d, i);
            }
        }
    });
    filter_button(ui, app, sr);
}

/// One Filter button on the bricks, top right: the room, the source and
/// "only what needs me" wait behind it. Its word counts the ones in use.
fn filter_word(app: &App) -> String {
    let on = app.work.room.is_some() as usize + (app.work.source != Source::Any) as usize + app.work.mine_only as usize;
    if on == 0 { "Filter".to_string() } else { format!("Filter, {on}") }
}

fn filter_width(ui: &egui::Ui, app: &App) -> f32 {
    crate::widgets::text_width(ui, &filter_word(app), ts(14.0)) + 44.0 + 12.0
}

fn filter_button(ui: &mut egui::Ui, app: &mut App, strip: egui::Rect) {
    let word = filter_word(app);
    let font = egui::FontId::new(ts(14.0), crate::theme::strong_family());
    let g = ui.painter().layout_no_wrap(word.clone(), font, crate::canvas::hx(0xfdf3dc));
    let size = Vec2::new(g.size().x + 44.0, g.size().y + 14.0);
    let r = egui::Rect::from_min_size(egui::pos2(strip.right() - size.x - 12.0, strip.top() + 12.0), size);
    let resp = ui.interact(r, egui::Id::new("work_filter_button"), Sense::click());
    let p = ui.painter();
    let fill = crate::canvas::hx(0x2a1606);
    p.rect_filled(r, size.y / 2.0, if resp.hovered() { crate::theme::mix(fill, crate::canvas::hx(0x5a3412), 0.5) } else { fill });
    if resp.has_focus() {
        p.rect_stroke(r.expand(3.0), size.y / 2.0, Stroke::new(2.0_f32, AMBER()));
    }
    crate::icons::draw(p, egui::Rect::from_center_size(egui::pos2(r.left() + 18.0, r.center().y), Vec2::splat(14.0)), Icon::Sliders, crate::canvas::hx(0xfdf3dc), 0.9);
    p.galley(egui::pos2(r.left() + 32.0, r.center().y - g.size().y / 2.0), g, crate::canvas::hx(0xfdf3dc));
    named(ui, &resp, egui::WidgetType::Button, &word, None);
    let id = ui.make_persistent_id("work_filter_popup");
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    egui::popup::popup_below_widget(ui, id, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_min_width(260.0);
        ui.spacing_mut().item_spacing.y = 10.0;
        let rooms: Vec<(u64, String)> = app.channels.iter().filter(|c| !c.archived).map(|c| (c.id, c.name.clone())).collect();
        // plain choices, not drop-downs: a list inside a pop-up stays open
        ui.label(RichText::new("Room").color(FOG()).size(ts(14.0)));
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut app.work.room, None, RichText::new("Every room").size(ts(14.0)));
            for (id, n) in &rooms {
                ui.selectable_value(&mut app.work.room, Some(*id), RichText::new(n).size(ts(14.0)));
            }
        });
        ui.label(RichText::new("Where it came from").color(FOG()).size(ts(14.0)));
        ui.horizontal_wrapped(|ui| {
            for s in Source::ALL {
                ui.selectable_value(&mut app.work.source, s, RichText::new(s.label()).size(ts(14.0)));
            }
        });
        ui.horizontal(|ui| {
            let mut mine = app.work.mine_only;
            switch(ui, &mut mine, AMBER(), "Only what needs me");
            ui.label(RichText::new("Only what needs me").color(CREAM()).size(ts(14.0)));
            app.work.mine_only = mine;
        });
        let filtered = !app.work.agents.is_empty() || app.work.room.is_some() || app.work.source != Source::Any || app.work.mine_only;
        if filtered && link(ui, "Clear filters").clicked() {
            app.work = crate::work::WorkUi { focus: None, ..Default::default() };
        }
    });
}

fn drop_on_agent(app: &mut App, d: Drag, to: usize) {
    let to_id = app.agents[to].id;
    let res = match d {
        Drag::Job { agent, qid } => match app.agents.iter().position(|a| a.id == agent) {
            Some(from) => app.work_hand_over(from, qid, to),
            None => Err("That agent is gone.".into()),
        },
        Drag::Note { room, note } => app.work_note_to(room, note, to_id).map(|_| ()),
        Drag::Running { .. } => Err("A running job can't change hands. Stop it first.".into()),
    };
    if let Err(why) = res {
        app.say(why);
    }
}

fn column(ui: &mut egui::Ui, app: &mut App, c: usize, cards: &[CardRef], w: f32, h: f32) {
    let needs = c == 0;
    // columns are space on the surface, not boxes; "Needs you" is the one
    // in ember
    let tint = if needs { EMBER() } else { FOG() };
    let fill = Color32::TRANSPARENT;
    let stroke = Stroke::NONE;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let zone = ui.interact(rect, egui::Id::new(("work_zone", c)), Sense::hover());
    spot(format!("col:{c}"), rect);
    let (dragging, only_hint) = dragged_or_hinted(ui.ctx());
    let accepts = c == 2 && matches!(dragging, Some(Drag::Running { .. }) | Some(Drag::Note { .. }));
    ui.painter().rect(rect, R_CARD, fill, stroke);
    if accepts && !only_hint && zone.contains_pointer() {
        ui.painter().rect_stroke(rect, R_CARD, Stroke::new(1.5_f32, AMBER()));
    } else if accepts {
        // where it could go, shown before (and during) the drag
        ui.painter().rect_stroke(rect, R_CARD, Stroke::new(1.0_f32, tinted(AMBER(), if only_hint { 70 } else { 120 })));
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 10.0))).layout(Layout::top_down(Align::Min)));
    let ui = &mut child;
    // title and count wrap onto two lines when large text leaves no room
    ui.horizontal_wrapped(|ui| {
        if needs {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            draw(ui.painter(), r, Icon::Bell, EMBER(), 1.0);
        }
        // Ideas stays in reach but speaks softer than Needs you and Now
        let ideas = c == 1;
        let title = RichText::new(TITLES[c]).color(if needs { EMBER() } else if ideas { FOG() } else { CREAM() }).size(ts(15.0));
        ui.label(if ideas { title } else { title.family(strong_family()) });
        count_pill(ui, cards.len(), tint);
    });
    ui.add_space(6.0);
    if c == 2 {
        confirm_stop(ui, app);
        pick_agent_for_note(ui, app);
    }
    egui::ScrollArea::vertical().drag_to_scroll(false).id_salt(("work_col", c)).auto_shrink([false, false]).show(ui, |ui| { crate::widgets::follow_focus(ui);
        // one width for every card: what the scroll area leaves beside its bar
        let w = ui.available_width();
        ui.set_max_width(w);
        ui.spacing_mut().item_spacing.y = 8.0;
        if cards.is_empty() && c == 0 && !app.work.mine_only {
            // the slim strip: just the good news
            ui.add(egui::Label::new(RichText::new("Nothing is waiting on you.").color(LAUREL()).size(ts(12.0))).wrap());
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new("Approvals and questions land here.").color(DIM()).size(ts(11.0))).wrap());
        } else if cards.is_empty() {
            ui.add(egui::Label::new(RichText::new(ABOUT[c]).color(FOG()).size(ts(12.0))).wrap());
            if c == 0 {
                ui.add_space(4.0);
                ui.label(RichText::new("Nothing is waiting on you.").color(LAUREL()).size(ts(12.0)));
            }
            if c == 2 {
                // who's free to take something, one click from their chat
                ui.add_space(8.0);
                let free: Vec<usize> = (0..app.agents.len()).filter(|i| !app.agents[*i].archived && app.agents[*i].session != SessionState::Working).collect();
                for i in free.into_iter().take(4) {
                    let (seed, palette, name, role) = {
                        let a = &app.agents[i];
                        (a.seed, a.palette, a.name.clone(), a.role.clone())
                    };
                    card(ui, BG_CARD(), BG_LINE(), false, |ui| {
                        who_line(ui, seed, palette, &name, "free", LAUREL());
                        clamped(ui, &plain(&role, 300), ts(11.5), FOG(), 3);
                        if link(ui, "Give it a job").on_hover_text(format!("Open {name}'s chat")).clicked() {
                            app.work_open(CardRef::Job(i, 0));
                        }
                    });
                }
            }
        }
        for (row, card) in cards.iter().enumerate() {
            let focused = app.work.focus == Some((c, row));
            match *card {
                CardRef::Need(i, msg) => need_card(ui, app, i, msg, focused),
                CardRef::Note(room, note) => note_card(ui, app, room, note, focused),
                CardRef::Job(i, qid) => match c {
                    2 => queued_card(ui, app, i, qid, focused),
                    3 => working_card(ui, app, i, qid, focused),
                    _ => done_card(ui, app, i, qid, focused),
                },
            }
        }
    });
    if accepts {
        if let Some(d) = zone.dnd_release_payload::<Drag>() {
            match *d {
                Drag::Running { agent } => app.work.confirm = Some(Confirm::Stop(agent)),
                Drag::Note { room, note } => app.work.pick_for = Some((room, note)),
                _ => {}
            }
        }
    }
}

fn count_pill(ui: &mut egui::Ui, n: usize, tint: Color32) {
    ui.label(RichText::new(n.to_string()).color(tint).size(ts(12.5)));
}

/// The frame every card shares: one surface, one radius, a full outline
/// (amber when the keyboard is on it).
fn card(ui: &mut egui::Ui, fill: Color32, line: Color32, focused: bool, add: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    // one level only: a card is a ground-tinted tile on the surface, with no
    // outline (a focus ring when the keyboard is on it)
    let _ = line;
    // plain rows on the page, as in the house's Work: only what needs the
    // person keeps a coloured card
    let stroke = if focused { Stroke::new(1.5_f32, accent_bright()) } else { Stroke::NONE };
    let plain = fill == BG_CARD() || fill == BG_PANEL();
    let fill = if plain { Color32::TRANSPARENT } else { fill };
    if plain {
        let top = ui.cursor().top();
        ui.painter().hline(ui.max_rect().x_range(), top, Stroke::new(1.0_f32, BG_CARD_HI()));
    }
    let r = egui::Frame::none()
        .fill(fill)
        .rounding(R_CARD)
        .stroke(stroke)
        .inner_margin(if plain { egui::Margin { left: 2.0, right: 2.0, top: 10.0, bottom: 8.0 } } else { egui::Margin::symmetric(10.0, 9.0) })
        .show(ui, |ui| {
            let w = ui.available_width();
            ui.set_width(w);
            ui.set_max_width(w);
            add(ui);
            spot("card-inner".into(), ui.min_rect());
            spot("card-room".into(), Rect::from_min_size(ui.min_rect().min, Vec2::new(w, 1.0)));
        })
        .response;
    spot("card".into(), r.rect);
    r
}

fn who_line(ui: &mut egui::Ui, seed: u64, palette: usize, name: &str, right: &str, right_tint: Color32) {
    // in a narrow column the state word goes under the name, so neither is cut
    let need = crate::widgets::text_width(ui, name, ts(12.5)) + crate::widgets::text_width(ui, right, ts(11.0)) + 32.0 + 24.0;
    if ui.available_width() < need {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
            crate::home::face(ui, r, seed, palette, false);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let n = ui.add(egui::Label::new(RichText::new(name).color(FOG()).size(ts(12.5))).truncate());
                spot("name".into(), n.rect);
                let tag = ui.add(egui::Label::new(RichText::new(right).color(right_tint).size(ts(11.0))).truncate());
                spot("tag".into(), tag.rect);
            });
        });
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        // the bird's face at the mockup's size, as on Home
        let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
        crate::home::face(ui, r, seed, palette, false);
        // the state word keeps its room on the right; a long name is cut
        // short with "…" (the full name is on hover), so the two never touch
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let tag = ui.label(RichText::new(right).color(right_tint).size(ts(11.0)));
            spot("tag".into(), tag.rect);
            ui.add_space(4.0);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let n = ui.add(egui::Label::new(RichText::new(name).color(FOG()).size(ts(12.5))).truncate());
                spot("name".into(), n.rect);
            });
        });
    });
}

/// Wrapped text cut to `rows` lines, the last ending in "…".
fn clamped(ui: &mut egui::Ui, text: &str, size: f32, color: Color32, rows: usize) {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), egui::FontId::proportional(size), color, ui.available_width());
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('\u{2026}');
    let galley = ui.fonts(|f| f.layout_job(job));
    ui.add(egui::Label::new(galley).selectable(false));
}

/// A card's text: markdown marks taken out, at most `n` characters.
fn plain(s: &str, n: usize) -> String {
    let t: String = crate::widgets::md_plain(s).split_whitespace().collect::<Vec<_>>().join(" ");
    crate::truncate(&t, n)
}

fn need_card(ui: &mut egui::Ui, app: &mut App, i: usize, msg: u64, focused: bool) {
    let Some(n) = app.need_for(i, msg) else { return };
    let (seed, palette, name, agent_id) = {
        let a = &app.agents[i];
        (a.seed, a.palette, a.name.clone(), a.id)
    };
    let tint = n.kind.tint();
    let _ = tint;
    card(ui, EMBER_WASH(), Color32::TRANSPARENT, focused, |ui| {
        who_line(ui, seed, palette, &name, n.kind.label(), tint);
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            draw(ui.painter(), r, n.kind.icon(), tint, 0.8);
            let words = ui.add(egui::Label::new(RichText::new(plain(&n.text, 160)).color(CREAM()).size(ts(14.0))).wrap().selectable(true).sense(Sense::hover()));
            spot(format!("need-words:{msg}"), words.rect);
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            match n.kind {
                NeedKind::Approval => {
                    let can = matches!(app.agents[i].parts.get(&msg), Some(MsgPart::Approval(a)) if !a.grant.is_empty()) || !app.agents[i].provider.is_real();
                    let allow = if can { ember_action(ui, Icon::Check, "Allow once") } else { action(ui, Icon::Check, "Allow once", CREAM(), false) };
                    spot(format!("allow:{msg}"), allow.rect);
                    if allow.clicked() {
                        app.answer_approval(i, msg, true);
                    }
                    if action(ui, Icon::Cross, "Decline", CREAM(), true).clicked() {
                        app.answer_approval(i, msg, false);
                    }
                }
                NeedKind::Question => {
                    let options = match app.agents[i].parts.get(&msg) {
                        Some(MsgPart::Question(q)) => q.options.clone(),
                        _ => Vec::new(),
                    };
                    for (k, o) in options.iter().enumerate() {
                        if action(ui, Icon::Send, o, CREAM(), true).clicked() {
                            if let Some(MsgPart::Question(q)) = app.agents[i].parts.get_mut(&msg) {
                                q.chosen = Some(k);
                            }
                            app.say(format!("Answered {name}: {o}"));
                        }
                    }
                }
                NeedKind::SignIn => {
                    if action(ui, Icon::Viewfinder, "Show its browser", IRIS(), true).clicked() {
                        app.show_browser_window(agent_id);
                    }
                    if action(ui, Icon::Check, "I'm signed in", LAUREL(), true).clicked() {
                        app.answer_browser_ask(agent_id, msg, crate::browsing::Choice::SignedIn);
                    }
                }
                NeedKind::Site => {
                    if ember_action(ui, Icon::Check, "Allow once").clicked() {
                        app.answer_browser_ask(agent_id, msg, crate::browsing::Choice::AllowOnce);
                    }
                    if action(ui, Icon::Cross, "Decline", CREAM(), true).clicked() {
                        app.answer_browser_ask(agent_id, msg, crate::browsing::Choice::Decline);
                    }
                }
                NeedKind::Stuck => {
                    if action(ui, Icon::Play, "Continue", AMBER(), true).clicked() {
                        app.stuck_continue(i, msg, None);
                    }
                    if action(ui, Icon::Stop, "Stop", CREAM(), true).clicked() {
                        app.stuck_stop(i, msg);
                    }
                }
                NeedKind::Limit => {
                    if action(ui, Icon::Play, "Run once anyway", AMBER(), true).clicked() {
                        app.limit_once(i, msg);
                    }
                    if action(ui, Icon::Gauge, "Raise", IRIS(), true).clicked() {
                        app.limit_raise(i, msg);
                    }
                }
            }
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if link(ui, "Open chat").clicked() {
                app.work_open(CardRef::Need(i, msg));
            }
            let c = crate::icons::icon_button(ui, Icon::Copy, FOG(), 24.0, "Copy details");
            spot(format!("copy-need:{msg}"), c.rect);
            if c.clicked() {
                crate::widgets::copy_noted(ui.ctx(), crate::widgets::md_plain(&n.text), c.rect.right_top());
            }
        });
    });
}

fn note_card(ui: &mut egui::Ui, app: &mut App, room: u64, note: u64, focused: bool) {
    let Some(c) = app.channels.iter().find(|c| c.id == room) else { return };
    let Some(n) = c.board.iter().find(|n| n.id == note).cloned() else { return };
    let room_name = c.name.clone();
    let id = egui::Id::new(("work_note", room, note));
    let r = ui.dnd_drag_source(id, Drag::Note { room, note }, |ui| {
        card(ui, BG_CARD(), BG_LINE(), focused, |ui| {
            ui.horizontal(|ui| {
                let col = if n.column == crate::board::Column::Next { "Next" } else { "Idea" };
                // the room's name gets what the column word leaves, cut to fit
                let room_w = ui.available_width() - crate::widgets::text_width(ui, col, ts(11.0)) - 12.0;
                let mut keep = 22;
                let mut shown = crate::truncate(&room_name, keep);
                while keep > 3 && crate::widgets::chip_width(ui, Some(Icon::Room), &shown) > room_w {
                    keep -= 1;
                    shown = format!("{}\u{2026}", room_name.chars().take(keep).collect::<String>().trim_end());
                }
                let _ = col;
                chip(ui, Some(Icon::Room), &shown, FOG());
            });
            ui.add_space(3.0);
            clamped(ui, &plain(&n.text, 400), ts(14.0), CREAM(), 4);
            let mut meta = format!("by {}", n.by);
            if let Some(o) = &n.owner {
                meta.push_str(&format!(" \u{b7} {o} looks after it"));
            }
            if let Some(h) = &n.handoff {
                if let crate::board::HandoffState::Failed(why) = app.handoff_state(h) {
                    meta = format!("{} couldn't finish it: {}", h.agent, crate::truncate(&why, 80));
                    ui.label(RichText::new(&meta).color(CORAL()).size(ts(11.0)));
                }
            }
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(("note_meta", room, note)), meta));
        });
    })
    .response;
    spot(format!("note:{note}"), r.rect);
    crate::widgets::name_only(ui, &r, &format!("Note from {room_name}: {}", plain(&n.text, 140)));
    hint(ui, &r, Drag::Note { room, note });
    let meta: String = ui.ctx().data(|d| d.get_temp(egui::Id::new(("note_meta", room, note)))).unwrap_or_default();
    r.on_hover_text(format!("{meta}\nDrag onto an agent's window, or onto Next, to hand it over"));
}

fn queued_card(ui: &mut egui::Ui, app: &mut App, i: usize, qid: u64, focused: bool) {
    let a = &app.agents[i];
    let Some(q) = a.queue.iter().find(|q| q.id == qid).cloned() else { return };
    let pos = a.queue.iter().filter(|x| x.state == QueueState::Waiting).position(|x| x.id == qid).unwrap_or(0) + 1;
    let (seed, palette, name, agent_id) = (a.seed, a.palette, a.name.clone(), a.id);
    let source = app.job_source(qid, &q.from);
    let from = match source {
        Source::You => "From you".to_string(),
        Source::Room => app.work_job_room(qid).and_then(|r| app.channels.iter().find(|c| c.id == r)).map(|c| c.name.clone()).unwrap_or_else(|| "A room".into()),
        _ if q.from.is_empty() => source.label().to_string(),
        _ => q.from.clone(),
    };
    let held = app.is_held(i);
    let confirming = app.work.confirm == Some(Confirm::Cancel(agent_id, qid));
    let id = egui::Id::new(("work_job", agent_id, qid));
    let resp = ui
        .dnd_drag_source(id, Drag::Job { agent: agent_id, qid }, |ui| {
            card(ui, BG_CARD(), BG_LINE(), focused, |ui| {
                let right = if held { "held at limit".to_string() } else if q.limit_until > 0 { "waiting for a limit".to_string() } else if q.wait.is_some() && pos == 1 { "waiting its turn".to_string() } else if pos == 1 { "next up".to_string() } else { format!("#{pos} in line") };
                who_line(ui, seed, palette, &name, &right, if held { CORAL() } else if q.wait.is_some() && pos == 1 { legible(AMBER()) } else { DIM() });
                ui.add_space(2.0);
                ui.add(egui::Label::new(RichText::new(plain(&q.text, 140)).color(CREAM()).size(ts(14.0))).wrap().selectable(false));
                if let Some(w) = q.wait.as_ref().filter(|_| pos == 1 && !held) {
                    let mut s = w.clone();
                    if let Some(c) = s.get_mut(0..1) {
                        c.make_ascii_uppercase();
                    }
                    ui.add(egui::Label::new(RichText::new(s).color(legible(AMBER())).size(ts(11.5))).wrap().selectable(false));
                }
                if !confirming {
                    let area = egui::Rect::from_min_max(ui.min_rect().min, egui::pos2(ui.max_rect().right(), ui.min_rect().bottom() + 34.0));
                    hover_actions(ui, area, ("queued", qid), |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if pos > 1 && crate::icons::icon_button(ui, Icon::Play, FOG(), 26.0, "Move to the front").clicked() {
                                let first = app.agents[i].queue.iter().find(|x| x.state == QueueState::Waiting).map(|x| x.id);
                                app.work_reorder(i, qid, first);
                            }
                            if pos == 1 && q.limit_until > 0 && crate::icons::icon_button(ui, Icon::Play, FOG(), 26.0, "Try now").clicked() {
                                app.limit_try_now(i);
                            }
                            if crate::icons::icon_button(ui, Icon::Cross, FOG(), 26.0, "Cancel this job").clicked() {
                                app.work.confirm = Some(Confirm::Cancel(agent_id, qid));
                            }
                        });
                    });
                }
                if confirming {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Cancel this job?").color(CREAM()).size(ts(12.0)));
                        if action(ui, Icon::Cross, "Cancel job", CORAL(), true).clicked() {
                            app.work.confirm = None;
                            app.work_cancel(agent_id, qid);
                        }
                        if link(ui, "Keep it").clicked() {
                            app.work.confirm = None;
                        }
                    });
                }
            });
        })
        .response;
    spot(format!("job:{qid}"), resp.rect);
    crate::widgets::name_only(ui, &resp, &format!("{name}, queued: {}", plain(&q.text, 140)));
    hint(ui, &resp, Drag::Job { agent: agent_id, qid });
    let resp = resp.on_hover_text(format!("{from} \u{b7} {}\nDrag to reorder, or onto another agent's window to hand it over", q.added));
    if let Some(d) = resp.dnd_hover_payload::<Drag>() {
        if matches!(*d, Drag::Job { .. } | Drag::Note { .. }) && *d != (Drag::Job { agent: agent_id, qid }) {
            // a line where it would land
            let y = resp.rect.top() - 4.0;
            ui.painter().line_segment([egui::pos2(resp.rect.left(), y), egui::pos2(resp.rect.right(), y)], Stroke::new(2.0_f32, AMBER()));
        }
    }
    if let Some(d) = resp.dnd_release_payload::<Drag>() {
        match *d {
            Drag::Job { agent, qid: moved } if agent == agent_id => app.work_reorder(i, moved, Some(qid)),
            Drag::Job { .. } | Drag::Note { .. } => drop_on_agent(app, *d, i),
            Drag::Running { .. } => app.work.confirm = Some(Confirm::Stop(match *d { Drag::Running { agent } => agent, _ => 0 })),
        }
    }
}

fn working_card(ui: &mut egui::Ui, app: &mut App, i: usize, qid: u64, focused: bool) {
    let a = &app.agents[i];
    let Some(q) = a.queue.iter().find(|q| q.id == qid).cloned() else { return };
    let (seed, palette, name, agent_id, session) = (a.seed, a.palette, a.name.clone(), a.id, a.session);
    // what it's doing right now: its latest tool, else the job itself
    let now_line = a
        .messages
        .iter()
        .rev()
        .take_while(|m| m.id > qid.saturating_sub(2))
        .find_map(|m| match (m.kind, a.parts.get(&m.id)) {
            (MsgKind::ToolCall, Some(MsgPart::Tool(t))) => Some(format!("{} {}", t.label, t.detail)),
            _ => None,
        })
        .unwrap_or_else(|| q.text.clone());
    let elapsed = if q.started > 0 { elapsed_label((crate::mail::now_secs() - q.started).max(0)) } else { "just started".into() };
    let ctx_share = if a.window() > 0 { a.context_used as f64 / a.window() as f64 } else { 0.0 };
    let paused = session != SessionState::Working;
    let tint = a.provider.tint();
    let spend = app.agents[i].provider.is_real().then(|| app.standing(i));
    let id = egui::Id::new(("work_run", agent_id));
    let r = ui.dnd_drag_source(id, Drag::Running { agent: agent_id }, |ui| {
        card(ui, BG_CARD(), tinted(LAUREL(), 90), focused, |ui| {
            who_line(ui, seed, palette, &name, &if paused { "paused".to_string() } else { elapsed }, if paused { AMBER() } else { DIM() });
            ui.add_space(2.0);
            ui.add(egui::Label::new(RichText::new(plain(&q.text, 140)).color(CREAM()).size(ts(14.0))).wrap());
            ui.add_space(5.0);
            let w = ui.available_width();
            let c = if ctx_share > 0.85 { CORAL() } else if ctx_share > 0.62 { AMBER() } else { tint };
            crate::cap::bar(ui, ctx_share, c, w);
        });
    })
    .response;
    spot(format!("run:{agent_id}"), r.rect);
    crate::widgets::name_only(ui, &r, &format!("{name}, working{}", if paused { " (paused)" } else { "" }));
    hint(ui, &r, Drag::Running { agent: agent_id });
    let money = spend.map(|s| format!("\n{}", crate::cap::today_line(&s))).unwrap_or_default();
    r.on_hover_text(format!("Now: {}\nContext {:.0}% full{money}\nDrag back to Queued to stop it and put it at the front", crate::truncate(&now_line, 120), ctx_share * 100.0));
}

fn done_card(ui: &mut egui::Ui, app: &mut App, i: usize, qid: u64, focused: bool) {
    let a = &app.agents[i];
    let Some(q) = a.queue.iter().find(|q| q.id == qid).cloned() else { return };
    let (seed, palette, name) = (a.seed, a.palette, a.name.clone());
    let failed = q.error.is_some();
    let when = if q.ended > 0 { clock(q.ended) } else { String::new() };
    let note = app.channels.iter().find_map(|c| c.board.iter().find(|n| n.handoff.as_ref().is_some_and(|h| h.qid == qid)).map(|n| (c.name.clone(), n.id, n.column)));
    let line = if failed { tinted(CORAL(), 110) } else { BG_LINE() };
    let resp = card(ui, BG_CARD(), line, focused, |ui| {
        who_line(ui, seed, palette, &name, &if failed { format!("failed {when}") } else { format!("done {when}") }, if failed { CORAL() } else { LAUREL() });
        ui.add_space(2.0);
        ui.add(egui::Label::new(RichText::new(plain(&q.text, 120)).color(CREAM()).size(ts(14.0))).wrap());
        // the words can be selected; Copy below takes all of them, not just
        // the lines the card has room for
        if let Some(why) = &q.error {
            let w = ui.add(egui::Label::new(RichText::new(crate::truncate(why, 160)).color(CORAL()).size(ts(11.5))).wrap().selectable(true).sense(Sense::hover()));
            spot(format!("done-words:{qid}"), w.rect);
        } else if !q.answer.trim().is_empty() {
            let head: String = q.answer.lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_string();
            let w = ui.add(egui::Label::new(RichText::new(plain(&head, 150)).color(FOG()).size(ts(12.0))).truncate().selectable(true).sense(Sense::hover()));
            spot(format!("done-words:{qid}"), w.rect);
        }
        // a failed job keeps its Retry in sight: that one needs him. The
        // rest wait for the pointer or the keyboard.
        let area = egui::Rect::from_min_max(ui.min_rect().min, egui::pos2(ui.max_rect().right(), ui.min_rect().bottom() + 34.0));
        let mut row = |ui: &mut egui::Ui| ui.horizontal(|ui| {
            if failed && action(ui, Icon::Play, "Retry", AMBER(), true).clicked() {
                if let Err(why) = app.work_retry(i, qid) {
                    app.say(why);
                }
            }
            if link(ui, "Open chat").clicked() {
                app.work_open(CardRef::Job(i, qid));
            }
            let whole = match &q.error {
                Some(why) => Some(("Copy error", why.clone())),
                None if !q.answer.trim().is_empty() => Some(("Copy answer", crate::widgets::md_plain(&q.answer))),
                None => None,
            };
            if let Some((label, text)) = whole {
                // a small icon, so the row never wraps in a narrow column
                let c = crate::icons::icon_button(ui, Icon::Copy, FOG(), 24.0, label);
                spot(format!("copy-done:{qid}"), c.rect);
                if c.clicked() {
                    crate::widgets::copy_noted(ui.ctx(), text, c.rect.right_top());
                }
            }
        });
        if failed {
            row(ui);
        } else {
            hover_actions(ui, area, ("done", qid), row);
        }
    });
    if let Some((room, id, col)) = &note {
        let moved = if *col == crate::board::Column::Done { "moved to Done" } else { "on the Board" };
        resp.on_hover_text(format!("Note #{id} in {room}, {moved}"));
    }
}

/// "40s", "4m 12s", "1h 05m".
fn elapsed_label(s: i64) -> String {
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
    }
}

fn clock(secs: i64) -> String {
    let t = crate::routines::local(secs);
    format!("{:02}:{:02}", t.hour, t.min)
}

/// The inline yes/no for stopping a running job, at the top of Queued.
fn confirm_stop(ui: &mut egui::Ui, app: &mut App) {
    let Some(Confirm::Stop(agent)) = app.work.confirm else { return };
    let Some(idx) = app.agents.iter().position(|a| a.id == agent) else {
        app.work.confirm = None;
        return;
    };
    let name = app.agents[idx].name.clone();
    card(ui, BG_DEEP(), Color32::TRANSPARENT, false, |ui| {
        ui.add(egui::Label::new(RichText::new(format!("Stop {name}? Its running job goes back to the front of the line; the turn in progress is lost.")).color(CREAM()).size(ts(12.0))).wrap());
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if action(ui, Icon::Stop, "Stop and requeue", CORAL(), true).clicked() {
                app.work.confirm = None;
                app.work_stop(agent);
            }
            if link(ui, "Keep going").clicked() {
                app.work.confirm = None;
            }
        });
    });
    ui.add_space(8.0);
}

/// A note dropped on Queued: pick who takes it.
fn pick_agent_for_note(ui: &mut egui::Ui, app: &mut App) {
    let Some((room, note)) = app.work.pick_for else { return };
    let members: Vec<usize> = match app.channels.iter().find(|c| c.id == room) {
        Some(c) => app.agents.iter().enumerate().filter(|(_, a)| !a.archived && a.provider.is_real() && (c.members.is_empty() || c.members.contains(&a.id))).map(|(i, _)| i).collect(),
        None => Vec::new(),
    };
    card(ui, EMBER_WASH(), Color32::TRANSPARENT, false, |ui| {
        ui.label(RichText::new("Who should take this note?").color(CREAM()).size(ts(12.0)));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for i in &members {
                let (seed, palette, name, id) = {
                    let a = &app.agents[*i];
                    (a.seed, a.palette, a.name.clone(), a.id)
                };
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                draw_avatar(ui.painter(), r, seed, palette);
                let resp = resp.on_hover_text(format!("Hand it to {name}"));
                named(ui, &resp, egui::WidgetType::Button, &format!("Hand it to {name}"), None);
                if resp.clicked() {
                    app.work.pick_for = None;
                    if let Err(why) = app.work_note_to(room, note, id) {
                        app.say(why);
                    }
                }
            }
            if members.is_empty() {
                ui.label(RichText::new("No agent in this room runs on a real engine.").color(FOG()).size(ts(11.5)));
            }
            if link(ui, "Not now").clicked() {
                app.work.pick_for = None;
            }
        });
    });
    ui.add_space(8.0);
}

/// Arrow keys move between cards, Enter opens one, Delete cancels a queued
/// job (after a yes).
fn keyboard(ui: &mut egui::Ui, app: &mut App, cols: &[Vec<CardRef>; 5]) {
    if ui.ctx().wants_keyboard_input() {
        return;
    }
    let (up, down, left, right, enter, del, esc) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::ArrowUp),
            i.key_pressed(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::ArrowLeft),
            i.key_pressed(egui::Key::ArrowRight),
            i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
            i.key_pressed(egui::Key::Escape),
        )
    });
    if esc {
        app.work.confirm = None;
        app.work.pick_for = None;
        app.work.focus = None;
        return;
    }
    let shown: Vec<usize> = (0..5).filter(|c| !cols[*c].is_empty()).collect();
    if shown.is_empty() {
        app.work.focus = None;
        return;
    }
    let mut f = app.work.focus.filter(|(c, r)| cols[*c].len() > *r);
    if up || down || left || right {
        f = Some(match f {
            None => (shown[0], 0),
            Some((c, r)) => {
                if up {
                    (c, r.saturating_sub(1))
                } else if down {
                    (c, (r + 1).min(cols[c].len() - 1))
                } else {
                    let k = shown.iter().position(|x| *x == c).unwrap_or(0);
                    let k = if left { k.saturating_sub(1) } else { (k + 1).min(shown.len() - 1) };
                    let nc = shown[k];
                    (nc, r.min(cols[nc].len() - 1))
                }
            }
        });
    }
    app.work.focus = f;
    let Some((c, r)) = f else { return };
    let card = cols[c][r];
    if enter {
        app.work_open(card);
    }
    if del {
        if let (2, CardRef::Job(i, qid)) = (c, card) {
            app.work.confirm = Some(Confirm::Cancel(app.agents[i].id, qid));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Approval, Question, QueueItem, Speaker};
    use crate::providers::Provider;

    /// Two real agents, A with three waiting jobs, nothing running.
    fn board() -> (App, usize, usize) {
        let mut app = App::demo();
        app.spend_day_override = Some(day_of(crate::mail::now_secs()));
        let (a, b) = (0, 1);
        // a clean slate: nothing waiting on the person yet
        for ag in app.agents.iter_mut() {
            ag.messages.clear();
            ag.parts.clear();
        }
        for i in [a, b] {
            app.agents[i].provider = Provider::Claude;
            app.agents[i].queue.clear();
            app.agents[i].session = SessionState::Paused;
            app.agents[i].limit.usd = None;
        }
        for (k, t) in ["one", "two", "three"].iter().enumerate() {
            app.agents[a].queue.push(QueueItem { id: 500 + k as u64, text: t.to_string(), state: QueueState::Waiting, added: "now".into(), from: "You".into(), ..Default::default() });
        }
        (app, a, b)
    }

    fn texts(app: &App, i: usize) -> Vec<String> {
        app.agents[i].queue.iter().filter(|q| q.state == QueueState::Waiting).map(|q| q.text.clone()).collect()
    }

    // ---- the real page, driven with pointer events

    use egui::{Event, PointerButton, Pos2};

    fn frame(ctx: &egui::Context, app: &mut App, size: Vec2, events: Vec<Event>) -> Vec<(String, Rect)> {
        SPOTS.with(|s| s.borrow_mut().clear());
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        input.events = events;
        let _ = ctx.run(input, |ctx| {
            SPOTS.with(|s| s.borrow_mut().clear());
            crate::theme::CARDS.with(|c| c.borrow_mut().clear());
            crate::shell::shell(ctx, app)
        });
        SPOTS.with(|s| s.borrow().clone())
    }

    fn at(spots: &[(String, Rect)], name: &str) -> Rect {
        spots.iter().find(|(n, _)| n == name).map(|(_, r)| *r).unwrap_or_else(|| panic!("{name} not drawn: {:?}", spots.iter().map(|s| &s.0).collect::<Vec<_>>()))
    }

    fn press(p: Pos2, down: bool) -> Event {
        Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: down, modifiers: Default::default() }
    }

    /// Press on `from`, move there in steps, let go on `to`.
    fn drag(ctx: &egui::Context, app: &mut App, size: Vec2, from: Pos2, to: Pos2) {
        // the pointer rests on the card a moment before the press, as a
        // hand does (the hover hint lights the windows first)
        frame(ctx, app, size, vec![Event::PointerMoved(from)]);
        frame(ctx, app, size, vec![]);
        frame(ctx, app, size, vec![press(from, true)]);
        for k in 1..=12 {
            let p = from + (to - from) * (k as f32 / 12.0);
            frame(ctx, app, size, vec![Event::PointerMoved(p)]);
        }
        frame(ctx, app, size, vec![press(to, false)]);
        frame(ctx, app, size, vec![]);
    }

    fn page() -> (egui::Context, App, usize, usize, Vec2) {
        let (mut app, a, b) = board();
        app.onboarded = true;
        app.tab = Tab_::Tasks;
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::allow_relayout(&ctx);
        let size = Vec2::new(1440.0, 900.0);
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        (ctx, app, a, b, size)
    }

    #[test]
    fn dragging_a_card_onto_a_face_hands_the_job_over() {
        // (the "face" is now the agent's arched window over the board;
        // the drag starts on the card's words, where a person grabs it)
        let (ctx, mut app, a, b, size) = page();
        let s = frame(&ctx, &mut app, size, vec![]);
        let from = at(&s, "job:501").center();
        let to = at(&s, &format!("face:{}", app.agents[b].id)).center();
        drag(&ctx, &mut app, size, from, to);
        assert_eq!(texts(&app, a), ["one", "three"]);
        assert!(app.agents[b].queue.iter().any(|q| q.text == "two"));
    }

    #[test]
    fn dragging_a_card_onto_another_of_the_same_agent_reorders() {
        let (ctx, mut app, a, _, size) = page();
        let s = frame(&ctx, &mut app, size, vec![]);
        drag(&ctx, &mut app, size, at(&s, "job:502").center(), at(&s, "job:500").center());
        assert_eq!(texts(&app, a), ["three", "one", "two"]);
    }

    #[test]
    fn dragging_a_running_card_to_queued_asks_first_then_stops() {
        let (ctx, mut app, a, _, size) = page();
        app.agents[a].queue[0].state = QueueState::Running;
        app.agents[a].session = SessionState::Working;
        app.agents[a].queue_paused = true; // nothing real starts in a test
        let s = frame(&ctx, &mut app, size, vec![]);
        let id = app.agents[a].id;
        let q = at(&s, "col:2");
        drag(&ctx, &mut app, size, at(&s, &format!("run:{id}")).center(), egui::pos2(q.center().x, q.bottom() - 30.0));
        assert_eq!(app.work.confirm, Some(Confirm::Stop(id)), "it asks before stopping");
        assert!(app.agents[a].session == SessionState::Working, "nothing stopped yet");
        app.work_stop(id);
        assert_eq!(app.agents[a].queue[0].text, "one");
        assert!(app.agents[a].queue[0].state == QueueState::Waiting);
    }

    #[test]
    fn dragging_a_room_note_onto_a_face_hands_it_over() {
        let (ctx, mut app, _, b, size) = page();
        let ci = app.channels.iter().position(|c| !c.archived).unwrap();
        let member = app.agents[b].id;
        if !app.channels[ci].members.contains(&member) {
            app.channels[ci].members.push(member);
        }
        app.channels[ci].board.push(crate::board::Note { id: 9_902, text: "Tidy the README".into(), column: crate::board::Column::Ideas, by: "You".into(), added: "now".into(), ..Default::default() });
        let s = frame(&ctx, &mut app, size, vec![]);
        drag(&ctx, &mut app, size, at(&s, "note:9902").center(), at(&s, &format!("face:{member}")).center());
        let n = app.channels[ci].board.iter().find(|n| n.id == 9_902).unwrap();
        assert!(n.handoff.as_ref().is_some_and(|h| h.agent_id == member), "handed over through the Board's own hand-off");
        assert!(app.agents[b].queue.iter().any(|q| q.state != QueueState::Done && app.board_job(q.id).is_some()));
    }

    #[test]
    fn keys_move_between_cards_and_delete_asks_before_cancelling() {
        let (ctx, mut app, a, _, size) = page();
        let key = |k: egui::Key| Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        // Needs you and Ideas are empty here, so the first card is Queued's
        frame(&ctx, &mut app, size, vec![key(egui::Key::ArrowDown)]);
        assert_eq!(app.work.focus, Some((2, 0)));
        frame(&ctx, &mut app, size, vec![key(egui::Key::ArrowDown)]);
        frame(&ctx, &mut app, size, vec![key(egui::Key::Delete)]);
        assert_eq!(app.work.confirm, Some(Confirm::Cancel(app.agents[a].id, 501)));
        assert_eq!(texts(&app, a).len(), 3, "nothing cancelled before the yes");
        frame(&ctx, &mut app, size, vec![key(egui::Key::Escape)]);
        assert_eq!(app.work.confirm, None);
        frame(&ctx, &mut app, size, vec![key(egui::Key::ArrowDown), key(egui::Key::Enter)]);
        assert!(app.tab == Tab_::Agents, "Enter opens the chat");
    }

    #[test]
    fn at_the_smallest_window_needs_you_stays_and_nothing_spills() {
        let (ctx, mut app, _, _, _) = page();
        for size in [Vec2::new(980.0, 640.0), Vec2::new(1440.0, 900.0), Vec2::new(1100.0, 700.0)] {
            for _ in 0..2 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let s = frame(&ctx, &mut app, size, vec![]);
            let needs = at(&s, "col:0");
            assert!(needs.left() >= 0.0 && needs.right() <= size.x, "Needs you is fully on screen at {size:?}: {needs:?}");
            assert!(needs.bottom() <= size.y + 0.5, "and not under the bottom edge: {needs:?}");
            // every card sits inside its column
            let cols: Vec<Rect> = (0..5).filter_map(|c| s.iter().find(|(n, _)| *n == format!("col:{c}")).map(|(_, r)| *r)).collect();
            for (n, r) in s.iter().filter(|(n, _)| n.starts_with("job:")) {
                assert!(cols.iter().any(|c| c.left() - 0.5 <= r.left() && r.right() <= c.right() + 0.5), "{n} {r:?} spills out of its column at {size:?}");
            }
        }
    }

    /// A full board: long names, markdown in roles, many notes.
    fn long_board() -> (egui::Context, App) {
        let (ctx, mut app, a, b, _) = page();
        app.agents[a].name = "Tansy Tournaments Coordinator".into();
        app.agents[a].role = "**Chair of Chess**  The Chair of Chess keeps the club calendar tidy and makes every opening draw fair, every week, for every member.".into();
        app.agents[b].name = "Sorrel Puzzles Organiser With A Very Long Name".into();
        app.agents[b].role = "The Puzzles Organiser picks the weekly chess puzzles, checks each solution and hands them to the teachers before each one.".into();
        let ci = app.channels.iter().position(|c| !c.archived).unwrap();
        app.channels[ci].name = "# The Gambits Of Very Long Room Names".into();
        for k in 0..6 {
            app.channels[ci].board.push(crate::board::Note { id: 9_700 + k, text: "Season scoreboard & 3-table plan ready for week 1: Table 1 = opening drill (2-hr practice/puzzle/review slot, Barnaby); Table 2 = 3-round friendly (wins/draws/losses per player); Table 3 = open for whoever comes.".repeat(2), column: crate::board::Column::Ideas, by: "Tansy Tournaments Coordinator".into(), added: "now".into(), ..Default::default() });
        }
        (ctx, app)
    }

    fn check_cards_fit(ctx: &egui::Context, app: &mut App, label: &str) {
        for size in [Vec2::new(980.0, 640.0), Vec2::new(1190.0, 780.0), Vec2::new(1440.0, 900.0)] {
            for _ in 0..3 {
                frame(ctx, app, size, vec![]);
            }
            let s = frame(ctx, app, size, vec![]);
            let cols: Vec<Rect> = (0..5).filter_map(|c| s.iter().find(|(n, _)| *n == format!("col:{c}")).map(|(_, r)| *r)).collect();
            let cards: Vec<Rect> = s.iter().filter(|(n, _)| n == "card").map(|(_, r)| *r).collect();
            let inners: Vec<Rect> = s.iter().filter(|(n, _)| n == "card-inner").map(|(_, r)| *r).collect();
            assert!(!cards.is_empty(), "{label}: cards drawn at {size:?}");
            for r in &cards {
                assert!(cols.iter().any(|c| c.left() - 0.5 <= r.left() && r.right() <= c.right() + 0.5), "{label}: a card {r:?} is wider than its column at {size:?}");
            }
            // no card's content is wider than the card gives it
            let rooms: Vec<Rect> = s.iter().filter(|(n, _)| n == "card-room").map(|(_, r)| *r).collect();
            for (inner, room) in inners.iter().zip(rooms.iter()) {
                assert!(inner.width() <= room.width() + 0.5, "{label}: content {:.1} wide in a card that gives it {:.1} at {size:?}", inner.width(), room.width());
            }
            // every card in a column is the same width
            for c in &cols {
                let ws: Vec<f32> = cards.iter().filter(|r| c.contains_rect(**r)).map(|r| r.width()).collect();
                if let (Some(lo), Some(hi)) = (ws.iter().cloned().reduce(f32::min), ws.iter().cloned().reduce(f32::max)) {
                    assert!(hi - lo < 0.5, "{label}: cards in one column differ in width {ws:?} at {size:?}");
                }
            }
            // each card's content stays inside its frame (inners come in the same order as cards)
            for (inner, outer) in inners.iter().zip(cards.iter()) {
                assert!(inner.right() <= outer.right() + 0.5 && inner.left() >= outer.left() - 0.5, "{label}: text {inner:?} spills out of its card {outer:?} at {size:?}");
            }
            // a name and its state word never touch
            let names: Vec<Rect> = s.iter().filter(|(n, _)| n == "name").map(|(_, r)| *r).collect();
            let tags: Vec<Rect> = s.iter().filter(|(n, _)| n == "tag").map(|(_, r)| *r).collect();
            assert_eq!(names.len(), tags.len());
            for (n, t) in names.iter().zip(tags.iter()) {
                // side by side, or the tag on its own line under the name
                assert!(n.right() <= t.left() + 0.5 || n.bottom() <= t.top() + 0.5, "{label}: name {n:?} runs into its tag {t:?} at {size:?}");
            }
        }
    }

    #[test]
    fn long_names_markdown_and_long_notes_stay_inside_their_cards() {
        let (ctx, mut app) = long_board();
        check_cards_fit(&ctx, &mut app, "free agents and ideas");
        // and with jobs in every column and things waiting on you
        let (a, b) = (0, 1);
        app.agents[a].queue[0].state = QueueState::Running;
        app.agents[a].session = SessionState::Working;
        app.agents[a].queue_paused = true;
        app.agents[a].queue[1].from = "Routine · Nightly check of everything".into();
        let today = crate::cap::Limit::default();
        app.agents[a].limit = today;
        app.agents[a].queue.push(QueueItem { id: 777, text: "Another running-shaped job with words".into(), state: QueueState::Waiting, from: "Wilma Bookkeeper of the long name".into(), ..Default::default() });
        let m = app.push_engine_message(b, Speaker::System, MsgKind::Approval, "x".into());
        app.agents[b].parts.insert(m, MsgPart::Approval(Approval { action: "Run a very long command name".into(), detail: "npm run build -- --filter=@scope/a-very-long-package-name-indeed".into(), state: ApprovalState::Pending, grant: String::new() }));
        check_cards_fit(&ctx, &mut app, "busy board");
    }

    #[test]
    fn markdown_marks_never_show_on_a_card() {
        assert_eq!(plain("**Chief of Staff**  The `chief`", 80), "Chief of Staff The chief");
    }

    #[test]
    fn the_rail_shows_the_needs_you_count() {
        let (mut app, a, _) = board();
        assert_eq!(app.needs_count(), 0);
        let m = app.push_engine_message(a, Speaker::System, MsgKind::Approval, "x".into());
        app.agents[a].parts.insert(m, MsgPart::Approval(Approval { action: "Run".into(), detail: "ls".into(), state: ApprovalState::Pending, grant: String::new() }));
        assert_eq!(app.needs_count(), 1);
    }

    #[test]
    fn reordering_moves_a_job_before_another() {
        let (mut app, a, _) = board();
        app.work_reorder(a, 502, Some(500));
        assert_eq!(texts(&app, a), ["three", "one", "two"]);
        app.work_reorder(a, 502, None);
        assert_eq!(texts(&app, a), ["one", "two", "three"]);
    }

    #[test]
    fn handing_over_moves_the_job_and_notes_it_in_both_chats() {
        let (mut app, a, b) = board();
        app.agents[a].prompts.insert(501, "two, in full".into());
        app.work_hand_over(a, 501, b).unwrap();
        assert_eq!(texts(&app, a), ["one", "three"]);
        assert!(app.agents[b].queue.iter().any(|q| q.text == "two, in full" && q.from == "You"), "the full task moves, with its source");
        assert!(app.agents[a].messages.last().unwrap().text.contains(&format!("to {}", app.agents[b].name)));
        assert!(app.agents[b].messages.iter().any(|m| m.text.contains(&format!("from {}", app.agents[a].name))));
    }

    #[test]
    fn a_job_a_room_or_workflow_waits_on_stays_put() {
        let (mut app, a, b) = board();
        app.flow_jobs.insert(500, Default::default());
        assert!(app.work_hand_over(a, 500, b).is_err());
        assert_eq!(texts(&app, a).len(), 3);
    }

    #[test]
    fn dragging_a_running_job_back_stops_it_and_requeues_it_first() {
        let (mut app, a, _) = board();
        app.agents[a].queue[1].state = QueueState::Running;
        app.agents[a].session = SessionState::Working;
        let id = app.agents[a].id;
        app.work_stop(id);
        assert!(app.agents[a].session == SessionState::Stopped);
        assert_eq!(app.agents[a].queue[0].text, "two", "back at the front");
        assert!(app.agents[a].queue[0].state == QueueState::Waiting);
    }

    #[test]
    fn cancelling_removes_only_that_job() {
        let (mut app, a, _) = board();
        let id = app.agents[a].id;
        app.work_cancel(id, 501);
        assert_eq!(texts(&app, a), ["one", "three"]);
    }

    #[test]
    fn needs_you_finds_all_five_kinds_and_acting_clears_them() {
        let (mut app, a, b) = board();
        app.agents[a].provider = Provider::Claude;
        for i in 0..app.agents.len() {
            app.agents[i].messages.clear();
        }
        let m1 = app.push_engine_message(a, Speaker::System, MsgKind::Approval, "x".into());
        app.agents[a].parts.insert(m1, MsgPart::Approval(Approval { action: "Run".into(), detail: "cargo test".into(), state: ApprovalState::Pending, grant: "Bash(cargo test)".into() }));
        let m2 = app.push_engine_message(a, Speaker::System, MsgKind::Question, "q".into());
        app.agents[a].parts.insert(m2, MsgPart::Question(Question { prompt: "Which?".into(), options: vec!["A".into(), "B".into()], chosen: None }));
        let m3 = app.push_engine_message(b, Speaker::System, MsgKind::BrowserAsk, "sign in".into());
        app.agents[b].parts.insert(m3, MsgPart::BrowserAsk(crate::browsing::BrowserAsk { kind: crate::browsing::AskKind::SignIn, site: "github.com".into(), detail: String::new(), outcome: None }));
        let m4 = app.push_engine_message(b, Speaker::System, MsgKind::BrowserAsk, "site".into());
        app.agents[b].parts.insert(m4, MsgPart::BrowserAsk(crate::browsing::BrowserAsk { kind: crate::browsing::AskKind::Site, site: "example.com".into(), detail: String::new(), outcome: None }));
        app.agents[b].limit.usd = Some(0.01);
        let s = crate::engines::Spend { model: "m".into(), input: 1, cached: 0, cache_write: 0, output: 1, cost_usd: Some(0.05) };
        app.record_spend(b, &s, &[]);
        app.agents[b].queue.push(QueueItem { id: 600, text: "x".into(), ..Default::default() });
        app.agents[b].session = SessionState::Working;
        assert!(!app.cap_gate(b));
        let kinds: Vec<NeedKind> = app.needs().iter().map(|n| n.kind).collect();
        for k in [NeedKind::Approval, NeedKind::Question, NeedKind::SignIn, NeedKind::Site, NeedKind::Limit] {
            assert!(kinds.contains(&k), "{k:?} missing from {kinds:?}");
        }
        assert_eq!(app.needs_count(), 5);
        // acting on them from the board
        app.answer_approval(a, m1, false);
        if let Some(MsgPart::Question(q)) = app.agents[a].parts.get_mut(&m2) {
            q.chosen = Some(0);
        }
        let limit_msg = app.needs().iter().find(|n| n.kind == NeedKind::Limit).unwrap().msg;
        app.limit_once(b, limit_msg);
        assert_eq!(app.needs_count(), 2, "approval, question and limit answered");
        // the filter by agent keeps only that agent's
        app.work.agents = vec![app.agents[a].id];
        assert_eq!(app.work_columns()[0].len(), 0);
        app.work.agents = vec![app.agents[b].id];
        assert_eq!(app.work_columns()[0].len(), 2);
    }

    #[test]
    fn done_shows_todays_jobs_and_a_failed_one_can_be_retried() {
        let (mut app, a, _) = board();
        let now = crate::mail::now_secs();
        app.agents[a].queue.push(QueueItem { id: 700, text: "ok".into(), state: QueueState::Done, ended: now, answer: "All good".into(), ..Default::default() });
        app.agents[a].queue.push(QueueItem { id: 701, text: "broke".into(), state: QueueState::Done, ended: now + 1, error: Some("The engine exited".into()), from: "You".into(), ..Default::default() });
        app.agents[a].queue.push(QueueItem { id: 702, text: "old".into(), state: QueueState::Done, ended: now - 3 * 86_400, ..Default::default() });
        let done = &app.work_columns()[4];
        assert_eq!(done.len(), 2, "yesterday's job isn't in Done today");
        assert_eq!(done[0], CardRef::Job(a, 701), "newest first");
        app.agents[a].prompts.insert(701, "broke, in full".into());
        app.work_retry(a, 701).unwrap();
        assert!(!app.agents[a].queue.iter().any(|q| q.id == 701));
        assert!(app.agents[a].queue.iter().any(|q| q.text == "broke, in full" && q.state != QueueState::Done));
    }

    #[test]
    fn filters_by_source_and_counts_follow() {
        let (mut app, a, _) = board();
        app.agents[a].queue[2].from = "Routine \u{b7} Morning".into();
        app.work.source = Source::Routine;
        assert_eq!(app.work_columns()[2].len(), 1);
        app.work.source = Source::You;
        assert_eq!(app.work_columns()[2].len(), 2);
        app.work.source = Source::Any;
        app.work.mine_only = true;
        let cols = app.work_columns();
        assert!(cols[1..].iter().all(|c| c.is_empty()), "only Needs you");
    }

    #[test]
    fn a_room_note_handed_over_from_the_board_becomes_a_queued_job() {
        let (mut app, _, b) = board();
        let ci = app.channels.iter().position(|c| !c.archived).unwrap();
        let room = app.channels[ci].id;
        let member = app.agents[b].id;
        if !app.channels[ci].members.contains(&member) {
            app.channels[ci].members.push(member);
        }
        app.channels[ci].board.push(crate::board::Note { id: 9_901, text: "Write the onboarding email".into(), column: crate::board::Column::Ideas, by: "You".into(), added: "now".into(), ..Default::default() });
        assert!(app.work_columns()[1].contains(&CardRef::Note(room, 9_901)));
        let qid = app.work_note_to(room, 9_901, member).unwrap();
        assert!(!app.work_columns()[1].contains(&CardRef::Note(room, 9_901)), "it left Ideas");
        assert!(app.agents[b].queue.iter().any(|q| q.id == qid));
        assert_eq!(app.job_source(qid, ""), Source::Room);
        let n = app.channels[ci].board.iter().find(|n| n.id == 9_901).unwrap();
        assert!(n.column == crate::board::Column::Next && n.owner.is_some(), "the note moves to Next with an owner, as on the Board");
    }
}
