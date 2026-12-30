//! Night shift: a goal and a deadline, planned by a lead agent into tasks
//! with owners and an order, checked by the person, then worked through
//! overnight by the room's agents. Each task is a board note; each runs as an
//! ordinary job (so the daily limits, folder turns and backup models all
//! apply). The Mac stays awake only while work is due. In the morning: a
//! report of what's done, what failed and what needs the person, with costs.
//!
//! Hard limits: the number of tasks and the total spend are asked at the
//! start; a task is tried at most twice; nothing new starts after the
//! deadline. Pause and Stop work at any time.

use serde::{Deserialize, Serialize};

use crate::board::Column;
use crate::flow::JobOut;
use crate::model::{App, QueueState};

pub const MAX_TASKS: usize = 12;
/// A task is tried at most this often (a limit can make it wait and retry).
pub const TRIES: u8 = 2;
/// How long a task waits after a limit when the engine names no reset time.
pub const LIMIT_WAIT: i64 = 15 * 60;
/// How much of an earlier task's answer goes to the tasks after it.
const HANDOFF: usize = 1500;
/// What a task is taken to cost before its agent has any history: a
/// cautious guess, so the first tasks don't run past the limit.
pub const FIRST_GUESS_USD: f64 = 0.50;
pub const FIRST_GUESS_TOKENS: u64 = 300_000;
/// An agent's recent average is taken up by this much, to be on the safe side.
const MARGIN: f64 = 1.25;
/// The token limit a shift gets when some of its agents have no known price.
pub const DEFAULT_MAX_TOKENS: u64 = 3_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShiftState {
    /// The lead agent is writing the plan.
    Planning,
    /// The plan waits for the person's Start.
    Review,
    Running,
    Paused,
    Done,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskState {
    Todo,
    Running,
    Done,
    Failed,
    NeedsYou,
    Skipped,
}

impl TaskState {
    pub fn word(self) -> &'static str {
        match self {
            TaskState::Todo => "To do",
            TaskState::Running => "Working",
            TaskState::Done => "Done",
            TaskState::Failed => "Failed",
            TaskState::NeedsYou => "Needs you",
            TaskState::Skipped => "Not started",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Task {
    /// 1-based, as the plan and the board say it.
    pub n: u32,
    pub title: String,
    pub detail: String,
    pub owner: u64,
    /// A model for this task only (empty: the agent's own).
    #[serde(default)]
    pub model: String,
    /// Tasks that must be done first (their `n`).
    #[serde(default)]
    pub after: Vec<u32>,
    #[serde(default)]
    pub note: Option<u64>,
    #[serde(default)]
    pub job: Option<u64>,
    pub state: TaskState,
    #[serde(default)]
    pub cost: f64,
    #[serde(default)]
    pub answer: String,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub tries: u8,
    /// Why it hasn't started yet, when that isn't plain (the limit, or its
    /// agent busy with another task). Shown on its row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<String>,
    /// Not before this time (after a limit).
    #[serde(default)]
    pub not_before: i64,
    /// The second opinion its answer is waiting on.
    #[serde(default)]
    pub review: Option<u64>,
    /// It asked for an OK on the way and went without.
    #[serde(default)]
    pub asked: bool,
    /// What the second opinion said, for the report.
    #[serde(default)]
    pub verdict: String,
    /// Tokens of its runs that have no known price (counted against the
    /// shift's token limit instead).
    #[serde(default)]
    pub tokens: u64,
    /// What earlier tries (before a limit made it wait) used.
    #[serde(default)]
    pub earlier: f64,
    #[serde(default)]
    pub earlier_tokens: u64,
    /// Held back for it while it (or its second opinion) runs.
    #[serde(default)]
    pub reserved: f64,
    #[serde(default)]
    pub reserved_tokens: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shift {
    pub id: u64,
    pub goal: String,
    pub deadline: i64,
    pub lead: u64,
    /// The room whose agents and board it uses.
    pub room: u64,
    pub state: ShiftState,
    pub tasks: Vec<Task>,
    pub max_tasks: usize,
    pub max_usd: f64,
    #[serde(default)]
    pub plan_job: Option<u64>,
    #[serde(default)]
    pub plan_error: Option<String>,
    #[serde(default)]
    pub started: i64,
    #[serde(default)]
    pub ended: i64,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub report: Option<String>,
    /// What planning cost.
    #[serde(default)]
    pub plan_cost: f64,
    /// Another agent reads each answer before it goes on the board.
    #[serde(default = "yes")]
    pub second_opinion: bool,
    /// The limit for runs with no known price (DeepSeek, an unlisted model).
    #[serde(default = "default_tokens")]
    pub max_tokens: u64,
}

fn default_tokens() -> u64 {
    DEFAULT_MAX_TOKENS
}

fn yes() -> bool {
    true
}

/// How far the live night shift has come, 0 at its start and 1 at its
/// deadline, by the clock: where the moon hangs on its arc.
pub fn moon(app: &crate::model::App) -> Option<f32> {
    let s = app.shifts.iter().find(|s| s.live() && s.started > 0)?;
    let now = crate::mail::now_secs();
    let span = (s.deadline - s.started).max(1) as f32;
    Some(((now - s.started) as f32 / span).clamp(0.0, 1.0))
}

impl Shift {
    pub fn live(&self) -> bool {
        matches!(self.state, ShiftState::Planning | ShiftState::Review | ShiftState::Running | ShiftState::Paused)
    }
    pub fn spent(&self) -> f64 {
        self.plan_cost + self.tasks.iter().map(|t| t.cost + t.earlier).sum::<f64>()
    }
    /// Tokens used on runs with no known price.
    pub fn tokens_used(&self) -> u64 {
        self.tasks.iter().map(|t| t.tokens + t.earlier_tokens).sum()
    }
    /// Held back for what's running now.
    pub fn reserved(&self) -> (f64, u64) {
        self.tasks.iter().filter(|t| t.state == TaskState::Running).fold((0.0, 0), |(d, n), t| (d + t.reserved, n + t.reserved_tokens))
    }
    pub fn count(&self, s: TaskState) -> usize {
        self.tasks.iter().filter(|t| t.state == s).count()
    }
}

/// The plan as the lead wrote it, before handles become agents.
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub title: String,
    pub detail: String,
    pub owner: String,
    pub after: Vec<u32>,
}

/// Read the lead's plan: a JSON object with a "tasks" list, maybe inside a
/// code fence or after some words. At most `max` tasks; a task can only wait
/// on tasks before it, so the order can't loop.
pub fn parse_plan(text: &str, max: usize) -> Result<Vec<Planned>, String> {
    let start = text.find('{').ok_or("The plan didn't come back as a list of tasks.")?;
    let end = text.rfind('}').ok_or("The plan didn't come back as a list of tasks.")?;
    if end <= start {
        return Err("The plan didn't come back as a list of tasks.".into());
    }
    let v: serde_json::Value = serde_json::from_str(&text[start..=end]).map_err(|_| "The plan came back, but not in a shape Rookery can read.".to_string())?;
    let list = v["tasks"].as_array().ok_or("The plan has no tasks in it.")?;
    let mut out = Vec::new();
    for (k, t) in list.iter().take(max.min(MAX_TASKS)).enumerate() {
        let n = k as u32 + 1;
        let title = t["title"].as_str().unwrap_or("").trim();
        if title.is_empty() {
            continue;
        }
        let mut after: Vec<u32> = t["after"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).filter(|x| *x >= 1 && *x < n).collect()).unwrap_or_default();
        after.sort_unstable();
        after.dedup();
        out.push(Planned {
            title: crate::truncate(title, 120),
            detail: crate::clip(t["detail"].as_str().unwrap_or("").trim(), 1200),
            owner: t["owner"].as_str().unwrap_or("").trim().trim_start_matches('@').to_lowercase(),
            after,
        });
    }
    if out.is_empty() {
        return Err("The plan has no tasks in it.".into());
    }
    Ok(out)
}

/// When an engine says its limit resets: Claude's "…limit reached|<unix>",
/// "try again in N minutes/hours", or a clock time. None when it doesn't say.
pub fn reset_at(err: &str, now: i64) -> Option<i64> {
    if let Some(t) = err.split('|').nth(1).and_then(|s| s.trim().split(|c: char| !c.is_ascii_digit()).next()).and_then(|s| s.parse::<i64>().ok()) {
        if t > now {
            return Some(t);
        }
    }
    let l = err.to_lowercase();
    let Some(at) = l.find("try again in ").map(|p| p + "try again in ".len()) else { return crate::limits::clock_at(err, now) };
    // "20 minutes", "1h 30m", "45s", "2 hours and 5 minutes"
    let mut total = 0i64;
    let mut num: Option<i64> = None;
    let mut digits = String::new();
    for c in l[at..].chars().chain([' ']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            num = digits.parse().ok();
            digits.clear();
        }
        if c.is_ascii_alphabetic() {
            if let Some(n) = num.take() {
                total += n * match c {
                    'h' => 3600,
                    'm' => 60,
                    's' => 1,
                    _ => return None,
                };
            }
        } else if c == '.' || c == ',' || c == ';' {
            break;
        }
    }
    (total > 0).then_some(now + total)
}

/// What the person fills in before the lead plans.
#[derive(Clone, Debug)]
pub struct Setup {
    pub open: bool,
    pub goal: String,
    pub room: u64,
    pub lead: u64,
    pub hour: u32,
    pub minute: u32,
    pub max_tasks: usize,
    pub max_usd: f64,
    /// For agents whose runs have no known price.
    pub max_tokens: u64,
    pub second_opinion: bool,
    /// The shift shown in the window.
    pub view: Option<u64>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup { open: false, goal: String::new(), room: 0, lead: 0, hour: 7, minute: 0, max_tasks: 6, max_usd: 3.0, max_tokens: DEFAULT_MAX_TOKENS, second_opinion: true, view: None }
    }
}

/// The next time the clock shows `hour:minute`.
pub fn next_time(now: i64, hour: u32, minute: u32) -> i64 {
    let t = crate::routines::local(now);
    let today = crate::routines::make_local(t.year, t.mon, t.mday, hour as i32, minute as i32);
    if today > now + 60 {
        today
    } else {
        crate::routines::make_local(t.year, t.mon, t.mday + 1, hour as i32, minute as i32)
    }
}

impl App {
    fn shift_room(&self, room: u64) -> Option<usize> {
        self.channels.iter().position(|c| c.id == room)
    }

    /// Ask the lead for a plan. Returns the shift's id.
    pub fn plan_shift(&mut self, goal: &str, room: u64, lead: u64, deadline: i64, max_tasks: usize, max_usd: f64) -> Result<u64, String> {
        let goal = goal.trim();
        if goal.is_empty() {
            return Err("Say what the night shift should get done.".into());
        }
        if self.shifts.iter().any(|s| s.live() && s.room == room) {
            return Err("This room already has a night shift. Finish or stop it first.".into());
        }
        let ci = self.shift_room(room).ok_or("That room is gone.")?;
        let members = self.channels[ci].members.clone();
        if !members.contains(&lead) {
            return Err("The lead has to be in the room.".into());
        }
        let now = crate::mail::now_secs();
        if deadline <= now {
            return Err("The deadline has passed already.".into());
        }
        let max_tasks = max_tasks.clamp(1, MAX_TASKS);
        let team: Vec<String> = members
            .iter()
            .filter_map(|m| self.agent_by_id(*m))
            .filter(|a| !a.archived)
            .map(|a| format!("- @{}: {} ({})", a.handle.trim_start_matches('@'), a.name, crate::truncate(a.role.trim(), 100)))
            .collect();
        let hours = (deadline - now) as f64 / 3600.0;
        let by = crate::routines::label(deadline, now);
        let prompt = format!(
            "You lead tonight's night shift for the person. They're asleep; the team works through the night. Later tasks are handed the earlier tasks' answers in their prompt.\n\nThe goal:\n{}\n\nDeadline: {by} (about {hours:.0} hours from now). At most {max_tasks} tasks. Budget: ${max_usd:.2} in all.\n\nThe team (use these handles exactly):\n{}\n\nPlan the work as tasks, each something one agent can do in one go and hand back. Give each task to the team member who fits it best, and spread the work across the team where it can run side by side. Put tasks in the order they should run; a task that needs another's result lists that task's number under \"after\". Each agent works in its own folder and can't open the others' folders, so whatever a later task needs has to be in the earlier task's hand-back (it's passed on). Nothing that sends, buys, publishes or deletes: those wait for the person in the morning.\n\nReply with only this JSON, nothing else:\n{{\"tasks\": [{{\"title\": \"short title\", \"detail\": \"what to do, and what to hand back\", \"owner\": \"@handle\", \"after\": []}}]}}",
            crate::guard::quote(goal),
            team.join("\n")
        );
        let qid = self.enqueue_task_shown(lead, &prompt, "Night shift", false)?;
        self.flow_jobs.insert(qid, JobOut::default());
        self.seed_counter += 1;
        let id = self.seed_counter;
        self.shifts.push(Shift {
            id,
            goal: goal.to_string(),
            deadline,
            lead,
            room,
            state: ShiftState::Planning,
            tasks: Vec::new(),
            max_tasks,
            max_usd: max_usd.max(0.0),
            plan_job: Some(qid),
            plan_error: None,
            started: 0,
            ended: 0,
            why: None,
            report: None,
            plan_cost: 0.0,
            second_opinion: true,
            max_tokens: DEFAULT_MAX_TOKENS,
        });
        let name = self.agent_by_id(lead).map(|a| a.name.clone()).unwrap_or_default();
        self.room_note(ci, format!("Night shift: {name} is planning \u{201c}{}\u{201d}.", crate::truncate(goal, 80)));
        Ok(id)
    }

    /// Turn the lead's answer into tasks with owners from the room.
    fn take_plan(&mut self, si: usize, text: &str) {
        let (room, lead, max) = (self.shifts[si].room, self.shifts[si].lead, self.shifts[si].max_tasks);
        let members: Vec<(u64, String)> = self
            .shift_room(room)
            .map(|ci| self.channels[ci].members.iter().filter_map(|m| self.agent_by_id(*m).map(|a| (a.id, a.handle.trim_start_matches('@').to_lowercase()))).collect())
            .unwrap_or_default();
        match parse_plan(text, max) {
            Ok(plan) => {
                let s = &mut self.shifts[si];
                s.tasks = plan
                    .into_iter()
                    .enumerate()
                    .map(|(k, p)| Task {
                        n: k as u32 + 1,
                        owner: members.iter().find(|(_, h)| *h == p.owner).map(|(id, _)| *id).unwrap_or(lead),
                        title: p.title,
                        detail: p.detail,
                        model: String::new(),
                        after: p.after,
                        note: None,
                        job: None,
                        state: TaskState::Todo,
                        cost: 0.0,
                        answer: String::new(),
                        error: None,
                        tries: 0,
                        not_before: 0,
                        review: None,
                        asked: false,
                        verdict: String::new(),
                        tokens: 0,
                        earlier: 0.0,
                        earlier_tokens: 0,
                        reserved: 0.0,
                        reserved_tokens: 0,
                        waiting: None,
                    })
                    .collect();
                s.plan_error = None;
            }
            Err(e) => self.shifts[si].plan_error = Some(e),
        }
        self.shifts[si].state = ShiftState::Review;
    }

    /// The person pressed Start: the tasks go on the board and work begins.
    pub fn start_shift(&mut self, id: u64) -> Result<(), String> {
        let si = self.shifts.iter().position(|s| s.id == id).ok_or("That night shift is gone.")?;
        if self.shifts[si].state != ShiftState::Review {
            return Err("It isn't waiting to start.".into());
        }
        if self.shifts[si].tasks.is_empty() {
            return Err("There are no tasks to start.".into());
        }
        let ci = self.shift_room(self.shifts[si].room).ok_or("That room is gone.")?;
        let tasks = self.shifts[si].tasks.clone();
        for t in &tasks {
            let owner = self.agent_by_id(t.owner).map(|a| a.name.clone());
            let text = if t.detail.is_empty() { format!("Night shift #{}: {}", t.n, t.title) } else { format!("Night shift #{}: {}\n\n{}", t.n, t.title, t.detail) };
            if let Ok(note) = self.board_add(ci, &text, Column::Next, "Night shift", None) {
                let _ = self.board_set_owner(ci, note, owner);
                if let Some(x) = self.shifts[si].tasks.iter_mut().find(|x| x.n == t.n) {
                    x.note = Some(note);
                }
            }
        }
        let s = &mut self.shifts[si];
        s.state = ShiftState::Running;
        s.started = crate::mail::now_secs();
        let (n, by) = (s.tasks.len(), crate::routines::label(s.deadline, s.started));
        self.room_note(ci, format!("Night shift started: {n} tasks on the board, until {by}."));
        self.tick_shifts();
        Ok(())
    }

    pub fn pause_shift(&mut self, id: u64, why: Option<String>) {
        if let Some(s) = self.shifts.iter_mut().find(|s| s.id == id && s.state == ShiftState::Running) {
            s.state = ShiftState::Paused;
            s.why = why;
        }
    }

    pub fn resume_shift(&mut self, id: u64) {
        if let Some(s) = self.shifts.iter_mut().find(|s| s.id == id && s.state == ShiftState::Paused) {
            s.state = ShiftState::Running;
            s.why = None;
        }
    }

    /// Stop now: tasks not started stay undone, running ones are stopped.
    pub fn stop_shift(&mut self, id: u64) {
        let Some(si) = self.shifts.iter().position(|s| s.id == id && s.live()) else { return };
        let jobs: Vec<(u64, u64)> = self.shifts[si].tasks.iter().filter(|t| t.state == TaskState::Running).filter_map(|t| t.job.map(|q| (q, t.owner))).chain(self.shifts[si].plan_job.filter(|_| self.shifts[si].state == ShiftState::Planning).map(|q| (q, self.shifts[si].lead))).collect();
        for (qid, agent) in jobs {
            self.stop_job(agent, qid);
        }
        for t in &mut self.shifts[si].tasks {
            if matches!(t.state, TaskState::Todo | TaskState::Running) {
                t.state = TaskState::Skipped;
                t.error = Some("stopped".into());
            }
        }
        self.shifts[si].state = ShiftState::Stopped;
        self.finish_shift(si, "You stopped it.");
    }

    /// Stop one job, whether it waits or runs (like a room's Stop).
    pub(crate) fn stop_job(&mut self, agent: u64, qid: u64) {
        self.flow_jobs.remove(&qid);
        let project = self.projects.of_job(qid);
        let Some(i) = self.agents.iter().position(|a| a.id == agent) else { return };
        let running = self.agents[i].queue.iter().any(|q| q.id == qid && q.state == QueueState::Running);
        if running {
            if let Some((mut run, _)) = self.runs.remove(&agent) {
                run.stop();
                self.changes_done(agent, project);
            }
            self.back_home(i);
        }
        self.agents[i].queue.retain(|q| q.id != qid);
        self.agents[i].prompts.remove(&qid);
    }

    /// Move every live shift on. Called every few frames.
    pub fn tick_shifts(&mut self) {
        let now = crate::mail::now_secs();
        for si in 0..self.shifts.len() {
            match self.shifts[si].state {
                ShiftState::Planning => self.tick_planning(si),
                ShiftState::Running | ShiftState::Paused => self.tick_running(si, now),
                _ => {}
            }
        }
        self.keep_awake();
    }

    fn tick_planning(&mut self, si: usize) {
        let Some(qid) = self.shifts[si].plan_job else { return };
        let lead = self.shifts[si].lead;
        let out = self.flow_jobs.get(&qid).cloned();
        let alive = self.job_alive(lead, qid);
        match out {
            Some(j) if j.done => {
                self.flow_jobs.remove(&qid);
                self.shifts[si].plan_cost = self.job_used(qid).0;
                match j.error {
                    Some(e) => {
                        self.shifts[si].plan_error = Some(format!("The lead couldn't plan it: {e}"));
                        self.shifts[si].state = ShiftState::Review;
                    }
                    None => self.take_plan(si, &j.text),
                }
                self.shifts[si].plan_job = None;
            }
            _ if !alive => {
                self.shifts[si].plan_job = None;
                self.shifts[si].plan_error = Some("Planning was cut off. Press Plan again.".into());
                self.shifts[si].state = ShiftState::Review;
            }
            _ => {}
        }
    }

    fn tick_running(&mut self, si: usize, now: i64) {
        // 1. collect what finished
        let n = self.shifts[si].tasks.len();
        for k in 0..n {
            let t = self.shifts[si].tasks[k].clone();
            let (TaskState::Running, Some(qid), None) = (t.state, t.job, t.review) else { continue };
            let (cost, tokens) = self.job_used(qid);
            self.shifts[si].tasks[k].cost = cost;
            self.shifts[si].tasks[k].tokens = tokens;
            let out = self.flow_jobs.get(&qid).cloned();
            let alive = self.job_alive(t.owner, qid);
            let ended = match out {
                Some(j) if j.done => Some(j),
                Some(_) if alive => None,
                _ => Some(JobOut { done: true, error: Some("the job was stopped".into()), ..Default::default() }),
            };
            let Some(j) = ended else { continue };
            self.flow_jobs.remove(&qid);
            self.task_ended(si, k, j, now);
        }
        // answers back from their second opinion go on the board now
        for k in 0..n {
            let Some(rid) = self.shifts[si].tasks[k].review else { continue };
            let Some(r) = self.reviews.iter().find(|r| r.id == rid).cloned() else {
                self.shifts[si].tasks[k].review = None;
                let t = self.shifts[si].tasks[k].clone();
                self.post_task(si, k, TaskState::Done, t.answer, t.asked, None);
                continue;
            };
            let by = self.agent_by_id(r.reviewer).map(|a| a.name.clone()).unwrap_or_default();
            let t = self.shifts[si].tasks[k].clone();
            let (answer, verdict) = match r.state {
                crate::secondop::State::Reviewing | crate::secondop::State::Fixing => continue,
                crate::secondop::State::Pass if r.round == 1 && !r.fixed_text.trim().is_empty() => (
                    r.fixed_text.clone(),
                    format!("Second opinion from {by}: sent back once, fixed, and passed on a second look. What it asked for:\n{}", crate::clip(&r.reasons, 600)),
                ),
                crate::secondop::State::Pass => (t.answer.clone(), format!("Second opinion from {by}: Pass.")),
                crate::secondop::State::Fixed => (
                    if r.fixed_text.trim().is_empty() { t.answer.clone() } else { r.fixed_text.clone() },
                    if r.still_open.is_empty() {
                        format!("Second opinion from {by}: sent back once, then fixed. What it asked for:\n{}", crate::clip(&r.reasons, 600))
                    } else {
                        format!("Second opinion from {by}: sent back once and fixed, but the second look still found:\n{}", crate::clip(&r.still_open, 600))
                    },
                ),
                crate::secondop::State::Failed => (t.answer.clone(), format!("The second opinion from {by} didn't finish ({}), so this is unchecked.", crate::truncate(&r.reasons, 160))),
            };
            let x = &mut self.shifts[si].tasks[k];
            x.review = None;
            x.verdict = verdict;
            x.cost += r.cost;
            x.reserved = 0.0;
            x.reserved_tokens = 0;
            self.post_task(si, k, TaskState::Done, answer, t.asked, None);
        }
        // 2. limits
        let s = &self.shifts[si];
        if s.state == ShiftState::Running && s.max_usd > 0.0 && s.spent() >= s.max_usd {
            let why = format!("It reached the ${:.2} you set for it.", s.max_usd);
            let id = s.id;
            self.pause_shift(id, Some(why));
        }
        let s = &self.shifts[si];
        if s.state == ShiftState::Running && s.max_tokens > 0 && s.tokens_used() >= s.max_tokens {
            let why = format!("It reached the {} tokens you set for agents with no known price.", crate::spend::short_tokens(s.max_tokens));
            let id = s.id;
            self.pause_shift(id, Some(why));
        }
        let past = now >= self.shifts[si].deadline;
        if past {
            for t in &mut self.shifts[si].tasks {
                if t.state == TaskState::Todo {
                    t.state = TaskState::Skipped;
                    t.error = Some("out of time".into());
                }
            }
        }
        // 3. start what's due
        if self.shifts[si].state == ShiftState::Running && !past {
            self.dispatch(si, now);
        }
        // 4. the end
        let s = &self.shifts[si];
        let open = s.tasks.iter().any(|t| matches!(t.state, TaskState::Todo | TaskState::Running));
        if !open {
            self.shifts[si].state = ShiftState::Done;
            self.finish_shift(si, if past { "The deadline came." } else { "Every task is through." });
        }
    }

    fn task_ended(&mut self, si: usize, k: usize, j: JobOut, now: i64) {
        let room = self.shifts[si].room;
        let t = self.shifts[si].tasks[k].clone();
        let ci = self.shift_room(room);
        let owner = self.agent_by_id(t.owner).map(|a| a.name.clone()).unwrap_or_else(|| "An agent".into());
        let state = if j.error.is_none() && j.asked_approval && j.text.trim().is_empty() {
            TaskState::NeedsYou
        } else if let Some(e) = &j.error {
            // a limit: wait for it to pass and try once more, if there's time
            let limit = matches!(crate::fallback::classify(e), Some(crate::fallback::Why::RateLimit | crate::fallback::Why::Quota));
            let at = reset_at(e, now).unwrap_or(now + LIMIT_WAIT);
            if limit && t.tries < TRIES && at < self.shifts[si].deadline {
                let x = &mut self.shifts[si].tasks[k];
                x.state = TaskState::Todo;
                x.job = None;
                x.earlier += x.cost;
                x.earlier_tokens += x.tokens;
                x.cost = 0.0;
                x.tokens = 0;
                x.reserved = 0.0;
                x.reserved_tokens = 0;
                x.not_before = at;
                x.error = Some(format!("waiting for a limit to pass ({})", crate::routines::label(at, now)));
                return;
            }
            TaskState::Failed
        } else {
            // it asked for something and was turned down, but still handed
            // its work back: done, and the board says what it couldn't do
            TaskState::Done
        };
        let answer = j.text.trim().to_string();
        // a second opinion first, then the board
        if state == TaskState::Done && self.shifts[si].second_opinion {
            let ask = format!("{}\n{}", t.title, t.detail);
            let shift = self.shifts[si].id;
            if self.review_answer(t.owner, Some(room), shift, t.n, &ask, &answer) {
                let rid = self.reviews.last().map(|r| r.id);
                let x = &mut self.shifts[si].tasks[k];
                x.answer = answer;
                x.asked = j.asked_approval;
                x.review = rid;
                return;
            }
        }
        self.post_task(si, k, state, answer, j.asked_approval, j.error.clone());
        let _ = (ci, owner);
    }

    /// A task's end: on the task, and as a comment on its board note.
    fn post_task(&mut self, si: usize, k: usize, state: TaskState, answer: String, asked: bool, error: Option<String>) {
        let t = self.shifts[si].tasks[k].clone();
        let ci = self.shift_room(self.shifts[si].room);
        let owner = self.agent_by_id(t.owner).map(|a| a.name.clone()).unwrap_or_else(|| "An agent".into());
        {
            let x = &mut self.shifts[si].tasks[k];
            x.state = state;
            x.reserved = 0.0;
            x.reserved_tokens = 0;
            x.answer = answer.clone();
            x.error = error.clone();
            x.asked = asked;
        }
        if let (Some(ci), Some(note)) = (ci, t.note) {
            let verdict = if t.verdict.is_empty() { String::new() } else { format!("\n\n{}", t.verdict) };
            let said = match state {
                TaskState::Done if asked => format!("{}\n\n(It asked for something on the way that needed your OK and went without it.){verdict}", crate::clip(&answer, 2000)),
                TaskState::Done => format!("{}{verdict}", crate::clip(&answer, 2000)),
                TaskState::NeedsYou => format!("Needs your OK in {owner}'s chat before it can finish.{}", if answer.is_empty() { String::new() } else { format!("\n\n{}", crate::clip(&answer, 1500)) }),
                _ => format!("Couldn't finish: {}", error.clone().unwrap_or_else(|| "no answer".into())),
            };
            let _ = self.board_comment_to(ci, note, &owner, &said, None);
            if state == TaskState::Done {
                let _ = self.board_move(ci, note, Column::Done);
            }
        }
    }

    fn dispatch(&mut self, si: usize, now: i64) {
        let s = self.shifts[si].clone();
        for t in &s.tasks {
            if t.state != TaskState::Todo || t.not_before > now {
                continue;
            }
            let ready = t.after.iter().all(|n| s.tasks.iter().find(|x| x.n == *n).is_none_or(|x| x.state == TaskState::Done));
            let blocked = t.after.iter().any(|n| s.tasks.iter().find(|x| x.n == *n).is_some_and(|x| matches!(x.state, TaskState::Failed | TaskState::Skipped | TaskState::NeedsYou)));
            if blocked {
                let k = self.shifts[si].tasks.iter().position(|x| x.n == t.n).unwrap();
                let x = &mut self.shifts[si].tasks[k];
                x.state = TaskState::Skipped;
                x.error = Some("a task it needed didn't finish".into());
                continue;
            }
            if !ready {
                continue;
            }
            // one task at a time per agent: the rest wait their turn here, not in its queue
            if self.shifts[si].tasks.iter().any(|x| x.owner == t.owner && x.state == TaskState::Running) {
                let who = self.agent_by_id(t.owner).map(|a| a.name.clone()).unwrap_or_default();
                self.set_waiting(si, t.n, Some(format!("Waits for {who} to finish its other task.")));
                continue;
            }
            // the limit: start it only if what's spent, what's held back for
            // the running tasks and this one's estimate (its second opinion
            // too) all fit
            let (usd, tokens) = self.guess_task(t.owner, &t.model, s.second_opinion);
            let sh = &self.shifts[si];
            let (held, held_tokens) = sh.reserved();
            let priced = self.price_known(t.owner, &t.model);
            let fits = if priced { sh.max_usd <= 0.0 || sh.spent() + held + usd <= sh.max_usd + 1e-9 } else { sh.max_tokens == 0 || sh.tokens_used() + held_tokens + tokens <= sh.max_tokens };
            if !fits {
                if !sh.tasks.iter().any(|x| x.state == TaskState::Running) {
                    let why = if priced {
                        format!("The next task (#{}) could pass the ${:.2} you set: {} spent, and it may need about {}.", t.n, sh.max_usd, crate::spend::money(sh.spent()), crate::spend::money(usd))
                    } else {
                        format!("The next task (#{}) could pass the {} tokens you set for agents with no known price.", t.n, crate::spend::short_tokens(sh.max_tokens))
                    };
                    let id = sh.id;
                    self.pause_shift(id, Some(why));
                    return;
                }
                let why = if priced {
                    format!(
                        "Waits: {} is left under the {} you set, with {} set aside for the running tasks, and it may need about {}. It starts when one of them finishes.",
                        crate::spend::money((sh.max_usd - sh.spent()).max(0.0)),
                        crate::spend::money(sh.max_usd),
                        crate::spend::money(held),
                        crate::spend::money(usd)
                    )
                } else {
                    format!(
                        "Waits: {} tokens are left under the {} you set, with {} set aside for the running tasks. It starts when one of them finishes.",
                        crate::spend::short_tokens(sh.max_tokens.saturating_sub(sh.tokens_used())),
                        crate::spend::short_tokens(sh.max_tokens),
                        crate::spend::short_tokens(held_tokens)
                    )
                };
                self.set_waiting(si, t.n, Some(why));
                continue;
            }
            // the most this run may spend: its estimate plus what's free
            // under the limit, so one task can't run far past its share
            let budget = (priced && sh.max_usd > 0.0).then(|| usd + (sh.max_usd - sh.spent() - held - usd).max(0.0));
            let handoff: Vec<String> = t
                .after
                .iter()
                .filter_map(|n| s.tasks.iter().find(|x| x.n == *n))
                .map(|x| format!("#{} {} ({}):\n{}", x.n, x.title, self.agent_by_id(x.owner).map(|a| a.name.clone()).unwrap_or_default(), crate::guard::quote(&crate::clip(&x.answer, HANDOFF))))
                .collect();
            let prompt = format!(
                "Night shift, while the person sleeps. The goal:\n{}\n\nYour task, #{} of {} (board note #{}): {}\n{}\n{}\nDo it now. Finish with what you made and where it is (files, links). Nothing that sends, buys, publishes or deletes: leave those for the person and say so. If you need the person, say exactly what, and stop.",
                crate::guard::quote(&s.goal),
                t.n,
                s.tasks.len(),
                t.note.unwrap_or(0),
                t.title,
                t.detail,
                if handoff.is_empty() { String::new() } else { format!("\nWhat the tasks before it handed back:\n\n{}\n", handoff.join("\n\n")) }
            );
            let k = self.shifts[si].tasks.iter().position(|x| x.n == t.n).unwrap();
            match self.enqueue_task_shown(t.owner, &prompt, "Night shift", false) {
                Ok(qid) => {
                    self.flow_jobs.insert(qid, JobOut::default());
                    if !t.model.trim().is_empty() {
                        self.job_models.insert(qid, t.model.trim().to_string());
                    }
                    if let Some(b) = budget {
                        self.job_budgets.insert(qid, b);
                    }
                    let x = &mut self.shifts[si].tasks[k];
                    x.reserved = if priced { usd } else { 0.0 };
                    x.reserved_tokens = if priced { 0 } else { tokens };
                    x.state = TaskState::Running;
                    x.waiting = None;
                    x.job = Some(qid);
                    x.tries += 1;
                    x.error = None;
                }
                Err(e) => {
                    let x = &mut self.shifts[si].tasks[k];
                    x.state = TaskState::Failed;
                    x.error = Some(e);
                }
            }
        }
    }

    fn set_waiting(&mut self, si: usize, n: u32, why: Option<String>) {
        if let Some(x) = self.shifts[si].tasks.iter_mut().find(|x| x.n == n) {
            x.waiting = why;
        }
    }

    /// What a job used: dollars (its cost, or its tokens at a known price
    /// list) and tokens with no known price.
    pub(crate) fn job_used(&self, qid: u64) -> (f64, u64) {
        self.job_costs.iter().filter(|c| c.job == qid).fold((0.0, 0), |(d, n), c| (d + c.cost + c.est, n + c.unknown_tokens))
    }

    /// Whether this agent's runs come with a dollar figure (their own price,
    /// or a known price list).
    pub fn price_known(&self, owner: u64, model: &str) -> bool {
        let Some(i) = self.agents.iter().position(|a| a.id == owner) else { return false };
        let a = &self.agents[i];
        let model = if model.trim().is_empty() { a.model.trim() } else { model.trim() };
        match a.provider {
            crate::providers::Provider::Claude => true,
            crate::providers::Provider::Codex => crate::savings::openai_price(model).is_some(),
            crate::providers::Provider::Custom if self.custom(a.endpoint).is_some_and(|c| c.local) => true,
            p => self.price_for(p, a.endpoint, model).is_some(),
        }
    }

    /// What a task by this agent is likely to use: its last few jobs'
    /// average, with a margin, or a cautious first guess. With a second
    /// opinion, a review's worth on top.
    pub fn guess_task(&self, owner: u64, model: &str, review: bool) -> (f64, u64) {
        let _ = model;
        let recent: Vec<&crate::spend::JobCost> = self.job_costs.iter().rev().filter(|c| c.agent_id == owner && c.tokens > 0).take(10).collect();
        let (usd, tokens) = if recent.is_empty() {
            (FIRST_GUESS_USD, FIRST_GUESS_TOKENS)
        } else {
            let n = recent.len() as f64;
            let usd = recent.iter().map(|c| c.cost + c.est).sum::<f64>() / n;
            let tokens = recent.iter().map(|c| c.tokens).sum::<u64>() as f64 / n;
            (usd * MARGIN, (tokens * MARGIN) as u64)
        };
        let k = if review { 1.5 } else { 1.0 };
        (usd * k, (tokens as f64 * k) as u64)
    }

    /// The morning report: in the room, as a notification, and on the shift.
    fn finish_shift(&mut self, si: usize, how: &str) {
        let now = crate::mail::now_secs();
        let s = self.shifts[si].clone();
        let mut lines = vec![
            format!("Night shift report: {}", crate::truncate(&s.goal, 120)),
            format!(
                "{how} {} of {} done, {} failed, {} need you, {} not started. Cost {}.",
                s.count(TaskState::Done),
                s.tasks.len(),
                s.count(TaskState::Failed),
                s.count(TaskState::NeedsYou),
                s.count(TaskState::Skipped),
                crate::spend::money(s.spent())
            ),
            String::new(),
        ];
        for t in &s.tasks {
            let who = self.agent_by_id(t.owner).map(|a| a.name.clone()).unwrap_or_default();
            let note = t.note.map(|n| format!(" (note #{n})")).unwrap_or_default();
            let why = match (&t.error, t.state) {
                (Some(e), TaskState::Failed | TaskState::Skipped) => format!(": {e}"),
                _ => String::new(),
            };
            lines.push(format!("{} \u{b7} #{} {}{note} \u{b7} {who} \u{b7} {}{why}", t.state.word(), t.n, t.title, crate::spend::money(t.cost)));
        }
        let report = lines.join("\n");
        self.shifts[si].report = Some(report.clone());
        self.shifts[si].ended = now;
        if let Some(ci) = self.shift_room(s.room) {
            self.room_note(ci, report);
        }
        let lead = self.agents.iter().position(|a| a.id == s.lead);
        let body = format!("{} of {} done, {} need you.", s.count(TaskState::Done), s.tasks.len(), s.count(TaskState::NeedsYou));
        self.notice(crate::notify::Kind::Finished, lead, "Night shift finished".into(), &body);
    }

    /// Keep the Mac awake while a shift has work due, and only then. The
    /// `caffeinate` ends by itself if Rookery quits (-w its process).
    fn keep_awake(&mut self) {
        let needed = self.shifts.iter().any(|s| s.state == ShiftState::Running && s.tasks.iter().any(|t| matches!(t.state, TaskState::Todo | TaskState::Running))) || self.projects_busy();
        if needed == self.awake.is_some() || cfg!(test) || crate::demo_only() {
            return;
        }
        if needed {
            self.awake = std::process::Command::new("/usr/bin/caffeinate").args(["-i", "-w", &std::process::id().to_string()]).spawn().ok();
        } else if let Some(mut c) = self.awake.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// The live shift of a room, if any.
    pub fn shift_in(&self, room: u64) -> Option<&Shift> {
        self.shifts.iter().find(|s| s.room == room && s.live())
    }
}

/// A made-up shift for the pictures (--view nightshift-*).
pub fn demo(app: &mut App, view: &str) {
    let room = app.channels[0].id;
    let m = app.channels[0].members.clone();
    let now = crate::mail::now_secs();
    let at = next_time(now, 7, 0);
    let goal = app.shift_setup.goal.clone();
    let lead = m[0];
    let o = |k: usize| m[k % m.len()];
    let rows: [(&str, &str, usize, &str, &[u32]); 5] = [
        ("Research winter niches", "Find 8 winter niches with steady Etsy demand and few strong sellers. Hand back a table: niche, demand sign, competition.", 1, "", &[]),
        ("Pick the three best", "From the research, pick three with the clearest buyer and a reason each.", 0, "", &[1]),
        ("Price check", "For each of the three, what do the top 10 listings charge?", 2, "haiku", &[1]),
        ("Write the case for each", "Half a page each: who buys it, why now, what it costs us.", 0, "", &[2, 3]),
        ("Draft the best one's listing", "Title, 13 tags and a description for the strongest. Don't publish.", 1, "", &[4]),
    ];
    let mut tasks: Vec<Task> = rows
        .iter()
        .enumerate()
        .map(|(k, (t, d, w, model, after))| Task {
            n: k as u32 + 1,
            title: t.to_string(),
            detail: d.to_string(),
            owner: o(*w),
            model: model.to_string(),
            after: after.to_vec(),
            note: None,
            job: None,
            state: TaskState::Todo,
            cost: 0.0,
            answer: String::new(),
            error: None,
            tries: 0,
            not_before: 0,
            review: None,
            asked: false,
            verdict: String::new(),
            tokens: 0,
            earlier: 0.0,
            earlier_tokens: 0,
            reserved: 0.0,
            reserved_tokens: 0,
            waiting: None,
        })
        .collect();
    let mut state = ShiftState::Review;
    let mut report = None;
    if view != "nightshift-plan" {
        state = ShiftState::Running;
        let done = [("Eight niches found; cosy reading kits and winter planners look strongest.", 0.21), ("Picked: reading kits, winter planners, cocoa gift tags.", 0.08), ("Top 10 listings charge US$4 to US$12; planners sit near US$7.", 0.02)];
        for (k, (a, c)) in done.iter().enumerate() {
            tasks[k].state = TaskState::Done;
            tasks[k].answer = a.to_string();
            tasks[k].cost = *c;
            tasks[k].note = Some(40 + k as u64);
        }
        tasks[3].state = TaskState::Running;
        tasks[3].reserved = 0.40;
        tasks[3].note = Some(43);
        tasks[4].note = Some(44);
        if view == "nightshift-report" {
            state = ShiftState::Done;
            tasks[3].state = TaskState::Done;
            tasks[3].answer = "Three half-page cases written to cases.md.".into();
            tasks[3].cost = 0.34;
            tasks[3].verdict = "Second opinion from Pike: sent back once, then fixed.".into();
            tasks[4].state = TaskState::NeedsYou;
            tasks[4].answer = "The listing draft is in listing.md. It wants to save a photo from the web first; that needs your OK.".into();
            tasks[4].cost = 0.12;
            report = Some(String::new());
        }
    }
    app.shifts.push(Shift { id: 9001, goal, deadline: at, lead, room, state, tasks, max_tasks: 6, max_usd: 3.0, max_tokens: DEFAULT_MAX_TOKENS, plan_job: None, plan_error: None, started: now - 3 * 3600, ended: if report.is_some() { now } else { 0 }, why: None, report, plan_cost: 0.04, second_opinion: true });
    app.shift_setup.view = Some(9001);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Permission, SessionState};
    use crate::providers::Provider;

    fn setup() -> (App, Vec<u64>, u64) {
        let mut app = App::demo();
        app.show_placeholders = false;
        let mut ids = Vec::new();
        for i in 0..3 {
            let a = &mut app.agents[i];
            a.provider = Provider::Claude;
            a.permission = Permission::Workspace;
            a.queue.clear();
            a.messages.clear();
            a.session = SessionState::Ready;
            ids.push(a.id);
        }
        let ci = app.new_room("night", "", ids.clone()).unwrap();
        let room = app.channels[ci].id;
        (app, ids, room)
    }

    /// End a job by hand, as a run would.
    fn finish(app: &mut App, qid: u64, text: &str, error: Option<&str>, cost: f64) {
        if let Some(j) = app.flow_jobs.get_mut(&qid) {
            j.done = true;
            j.text = text.into();
            j.error = error.map(String::from);
        }
        for a in &mut app.agents {
            for q in &mut a.queue {
                if q.id == qid {
                    q.state = QueueState::Done;
                }
            }
        }
        if cost > 0.0 {
            app.job_costs.push(crate::spend::JobCost { job: qid, cost, ..Default::default() });
        }
    }

    fn handle(app: &App, id: u64) -> String {
        app.agent_by_id(id).unwrap().handle.trim_start_matches('@').to_string()
    }

    #[test]
    fn a_plan_is_read_from_fenced_json_and_its_order_cannot_loop() {
        let text = "Here's the plan:\n```json\n{\"tasks\": [{\"title\": \"Research\", \"detail\": \"find 5\", \"owner\": \"@Wren\", \"after\": [2, 1]}, {\"title\": \"Draft\", \"owner\": \"quill\", \"after\": [1, 1, 3]}, {\"title\": \"\"}, {\"title\": \"Extra\"}]}\n```";
        let p = parse_plan(text, 3).unwrap();
        assert_eq!(p.len(), 2, "an empty title is dropped, and at most 3 were read");
        assert_eq!(p[0].after, Vec::<u32>::new(), "a task can't wait on itself or a later one");
        assert_eq!(p[1].after, vec![1]);
        assert_eq!(p[0].owner, "wren");
        assert!(parse_plan("I couldn't do it.", 5).is_err());
        assert!(parse_plan("{\"steps\": []}", 5).is_err());
    }

    #[test]
    fn a_limit_says_when_it_resets() {
        assert_eq!(reset_at("Claude AI usage limit reached|1766440800", 1_766_400_000), Some(1_766_440_800));
        assert_eq!(reset_at("Rate limited. Try again in 20 minutes.", 1000), Some(1000 + 1200));
        assert_eq!(reset_at("overloaded", 1000), None);
        assert_eq!(reset_at("Rate limit reached. Please try again in 1h 30m.", 1000), Some(1000 + 5400));
        assert_eq!(reset_at("try again in 45s", 1000), Some(1045));
        assert_eq!(reset_at("try again in 2 hours and 5 minutes", 1000), Some(1000 + 7500));
    }

    #[test]
    fn a_night_shift_plans_runs_in_order_hands_answers_on_and_reports() {
        let (mut app, ids, room) = setup();
        let now = crate::mail::now_secs();
        let id = app.plan_shift("Find one digital product to sell", room, ids[0], now + 6 * 3600, 5, 2.0).unwrap();
        let plan_job = app.shifts[0].plan_job.unwrap();
        assert!(app.agents[0].prompts[&plan_job].contains("Reply with only this JSON"));
        let plan = format!(
            "{{\"tasks\": [{{\"title\": \"Research niches\", \"detail\": \"three niches\", \"owner\": \"@{}\"}}, {{\"title\": \"Pick one\", \"owner\": \"@{}\", \"after\": [1]}}, {{\"title\": \"Outline it\", \"owner\": \"@nobody\", \"after\": [2]}}]}}",
            handle(&app, ids[1]),
            handle(&app, ids[2])
        );
        finish(&mut app, plan_job, &plan, None, 0.01);
        app.tick_shifts();
        app.shifts[0].second_opinion = false;
        assert_eq!(app.shifts[0].state, ShiftState::Review);
        assert_eq!(app.shifts[0].tasks.iter().map(|t| t.owner).collect::<Vec<_>>(), vec![ids[1], ids[2], ids[0]], "an unknown handle goes to the lead");
        app.start_shift(id).unwrap();
        let ci = app.channels.iter().position(|c| c.id == room).unwrap();
        assert_eq!(app.channels[ci].board.iter().filter(|n| n.text.starts_with("Night shift #")).count(), 3, "each task is a board note");
        // only the first can start
        let t = &app.shifts[0].tasks;
        assert_eq!((t[0].state, t[1].state, t[2].state), (TaskState::Running, TaskState::Todo, TaskState::Todo));
        let q1 = t[0].job.unwrap();
        finish(&mut app, q1, "Candles, planners, recipe cards.", None, 0.05);
        app.tick_shifts();
        let t = &app.shifts[0].tasks;
        assert_eq!((t[0].state, t[1].state), (TaskState::Done, TaskState::Running));
        let q2 = t[1].job.unwrap();
        let p2 = app.agents[2].prompts[&q2].clone();
        assert!(p2.contains("Candles, planners, recipe cards.") && p2.contains("#1 Research niches"), "the answer is handed on: {p2}");
        let note1 = app.shifts[0].tasks[0].note.unwrap();
        let n1 = app.channels[ci].board.iter().find(|n| n.id == note1).unwrap();
        assert_eq!(n1.column, Column::Done);
        assert!(n1.comments.iter().any(|c| c.text.contains("Candles")));
        // the second fails for good: the third can't run, and the report says so
        finish(&mut app, q2, "", Some("npm exited with code 1"), 0.0);
        app.tick_shifts();
        let s = &app.shifts[0];
        assert_eq!(s.state, ShiftState::Done);
        assert_eq!((s.tasks[1].state, s.tasks[2].state), (TaskState::Failed, TaskState::Skipped));
        let r = s.report.clone().unwrap();
        assert!(r.contains("1 of 3 done, 1 failed, 0 need you, 1 not started") && r.contains("Cost US$0.06"), "{r}");
        assert!(app.channels[ci].messages.iter().any(|m| m.text.starts_with("Night shift report")));
    }

    #[test]
    fn the_spend_limit_pauses_a_limit_waits_and_the_deadline_stops_new_work() {
        let (mut app, ids, room) = setup();
        let now = crate::mail::now_secs();
        let id = app.plan_shift("Write three posts", room, ids[0], now + 3600, 5, 1.00).unwrap();
        let plan_job = app.shifts[0].plan_job.unwrap();
        let h = handle(&app, ids[1]);
        finish(&mut app, plan_job, &format!("{{\"tasks\": [{{\"title\": \"A\", \"owner\": \"@{h}\"}}, {{\"title\": \"B\", \"owner\": \"@{h}\"}}]}}"), None, 0.0);
        app.tick_shifts();
        app.shifts[0].second_opinion = false;
        app.start_shift(id).unwrap();
        // one at a time for the same agent
        assert_eq!(app.shifts[0].tasks[1].state, TaskState::Todo);
        // a rate limit: the task waits for it to pass, then tries again
        let q = app.shifts[0].tasks[0].job.unwrap();
        let ai = app.agents.iter().position(|a| a.id == ids[1]).unwrap();
        assert!(!app.wait_for_limit(ai, q, None, "Claude AI usage limit reached. Try again in 10 minutes."), "the shift does the waiting, it has a deadline");
        finish(&mut app, q, "", Some("API Error: 429 Too Many Requests. Try again in 10 minutes."), 0.0);
        app.tick_shifts();
        let t = &app.shifts[0].tasks[0];
        assert!(t.state == TaskState::Todo && t.not_before > now + 500 && t.tries == 1, "{:?}", t.state);
        // B runs meanwhile, and goes over the budget: the shift pauses
        let qb = app.shifts[0].tasks[1].job.unwrap();
        finish(&mut app, qb, "Post B", None, 1.25);
        app.tick_shifts();
        assert_eq!(app.shifts[0].state, ShiftState::Paused);
        assert!(app.shifts[0].why.as_deref().unwrap().contains("$1.00"));
        // the deadline passes: A never starts again, and the report comes
        app.resume_shift(id);
        app.shifts[0].deadline = now - 1;
        app.shifts[0].max_usd = 10.0;
        app.tick_shifts();
        let s = &app.shifts[0];
        assert_eq!(s.state, ShiftState::Done);
        assert_eq!(s.tasks[0].state, TaskState::Skipped);
        assert!(s.report.as_deref().unwrap().contains("The deadline came."));
    }

    #[test]
    fn a_task_that_was_refused_a_tool_but_answered_still_counts_and_unblocks_the_next() {
        let (mut app, ids, room) = setup();
        let now = crate::mail::now_secs();
        let id = app.plan_shift("Two steps", room, ids[0], now + 3600, 5, 1.0).unwrap();
        let q = app.shifts[0].plan_job.unwrap();
        let h = handle(&app, ids[1]);
        finish(&mut app, q, &format!("{{\"tasks\": [{{\"title\": \"A\", \"owner\": \"@{h}\"}}, {{\"title\": \"B\", \"owner\": \"@{h}\", \"after\": [1]}}]}}"), None, 0.0);
        app.tick_shifts();
        app.shifts[0].second_opinion = false;
        app.start_shift(id).unwrap();
        let qa = app.shifts[0].tasks[0].job.unwrap();
        app.flow_job_approval(qa);
        finish(&mut app, qa, "Wrote a.md. One listing was denied, so I skipped it.", None, 0.0);
        app.tick_shifts();
        let t = &app.shifts[0].tasks;
        assert_eq!((t[0].state, t[1].state), (TaskState::Done, TaskState::Running));
        let ci = app.channels.iter().position(|c| c.id == room).unwrap();
        let n = app.channels[ci].board.iter().find(|n| Some(n.id) == t[0].note).unwrap();
        assert!(n.comments.iter().any(|c| c.text.contains("needed your OK")));
        // with nothing handed back, it needs the person
        let qb = t[1].job.unwrap();
        app.flow_job_approval(qb);
        finish(&mut app, qb, "", None, 0.0);
        app.tick_shifts();
        assert_eq!(app.shifts[0].tasks[1].state, TaskState::NeedsYou);
    }

    #[test]
    fn an_answer_waits_for_its_second_opinion_and_goes_on_the_board_fixed() {
        let (mut app, ids, room) = setup();
        let now = crate::mail::now_secs();
        let id = app.plan_shift("Plants", room, ids[0], now + 3600, 5, 1.0).unwrap();
        let q = app.shifts[0].plan_job.unwrap();
        let h = handle(&app, ids[1]);
        finish(&mut app, q, &format!("{{\"tasks\": [{{\"title\": \"List plants\", \"owner\": \"@{h}\"}}, {{\"title\": \"Calendar\", \"owner\": \"@{h}\", \"after\": [1]}}]}}"), None, 0.0);
        app.tick_shifts();
        app.start_shift(id).unwrap();
        let qa = app.shifts[0].tasks[0].job.unwrap();
        finish(&mut app, qa, "Fern, cactus, rock", None, 0.01);
        app.tick_shifts();
        // not on the board yet, and the next task waits for it
        let t = app.shifts[0].tasks.clone();
        assert_eq!((t[0].state, t[1].state), (TaskState::Running, TaskState::Todo));
        let r = app.reviews.last().unwrap().clone();
        assert_ne!(r.reviewer, ids[1], "someone else reviews it");
        let ci = app.channels.iter().position(|c| c.id == room).unwrap();
        assert!(app.channels[ci].board.iter().find(|n| Some(n.id) == t[0].note).unwrap().comments.is_empty());
        finish(&mut app, r.job.unwrap(), "SEND BACK: a rock isn't a plant", None, 0.0);
        app.tick_reviews();
        let fix = app.reviews.last().unwrap().fix_job.unwrap();
        finish(&mut app, fix, "Fern, cactus, pothos", None, 0.0);
        app.tick_reviews();
        app.tick_shifts();
        // the reviewer takes a second look at the fix before it goes on
        assert_eq!(app.shifts[0].tasks[1].state, TaskState::Todo, "waits for the second look");
        let look = app.reviews.last().unwrap().job.unwrap();
        assert!(app.agents.iter().find(|a| a.id == r.reviewer).unwrap().prompts[&look].contains("Fern, cactus, pothos"));
        finish(&mut app, look, "PASS", None, 0.0);
        app.tick_reviews();
        app.tick_shifts();
        let t = app.shifts[0].tasks.clone();
        assert_eq!((t[0].state, t[1].state), (TaskState::Done, TaskState::Running));
        assert_eq!(t[0].answer, "Fern, cactus, pothos", "the fixed answer is the one passed on");
        let note = app.channels[ci].board.iter().find(|n| Some(n.id) == t[0].note).unwrap();
        let c = &note.comments[0].text;
        assert!(c.contains("Fern, cactus, pothos") && c.contains("sent back once, fixed, and passed on a second look") && c.contains("a rock isn't a plant"), "{c}");
        assert!(app.agents[1].prompts[&t[1].job.unwrap()].contains("Fern, cactus, pothos"));
    }

    #[test]
    fn stop_ends_a_shift_and_drops_its_waiting_jobs() {
        let (mut app, ids, room) = setup();
        let now = crate::mail::now_secs();
        let id = app.plan_shift("Anything", room, ids[0], now + 3600, 5, 1.0).unwrap();
        let plan_job = app.shifts[0].plan_job.unwrap();
        app.stop_shift(id);
        assert_eq!(app.shifts[0].state, ShiftState::Stopped);
        assert!(!app.agents[0].queue.iter().any(|q| q.id == plan_job), "the lead's planning job is gone");
        assert!(app.plan_shift("Again", room, ids[0], now + 3600, 5, 1.0).is_ok(), "the room is free for another");
    }
    /// Three tasks for three agents, all ready at once, under a small limit:
    /// they start only as the limit allows, and it is never passed.
    #[test]
    fn parallel_tasks_start_only_as_far_as_the_limit_allows() {
        let (mut app, ids, room) = setup();
        let now = crate::mail::now_secs();
        // each agent's recent runs cost about $0.50
        for (k, id) in ids.iter().enumerate() {
            app.job_costs.push(crate::spend::JobCost { job: 70_000 + k as u64, agent_id: *id, cost: 0.50, tokens: 20_000, ..Default::default() });
        }
        let id = app.plan_shift("Three posts", room, ids[0], now + 3600, 5, 1.40).unwrap();
        let plan_job = app.shifts[0].plan_job.unwrap();
        let hs: Vec<String> = ids.iter().map(|i| handle(&app, *i)).collect();
        finish(&mut app, plan_job, &format!("{{\"tasks\": [{{\"title\": \"A\", \"owner\": \"@{}\"}}, {{\"title\": \"B\", \"owner\": \"@{}\"}}, {{\"title\": \"C\", \"owner\": \"@{}\"}}]}}", hs[0], hs[1], hs[2]), None, 0.0);
        app.tick_shifts();
        app.shifts[0].second_opinion = false;
        app.start_shift(id).unwrap();
        let running = |app: &App| app.shifts[0].tasks.iter().filter(|t| t.state == TaskState::Running).count();
        assert_eq!(running(&app), 2, "two fit under $1.40 at about $0.63 each; the third waits");
        // the one waiting says why, in plain words
        let why = app.shifts[0].tasks[2].waiting.clone().unwrap_or_default();
        assert!(why.contains("left under") && why.contains("$1.40"), "{why:?}");
        // they finish at about what was guessed: the third now fits
        for k in 0..2 {
            let q = app.shifts[0].tasks[k].job.unwrap();
            finish(&mut app, q, "done", None, 0.35);
        }
        app.tick_shifts();
        assert_eq!(running(&app), 1);
        assert_eq!(app.shifts[0].tasks[2].waiting, None, "started: no longer waiting");
        let q = app.shifts[0].tasks[2].job.unwrap();
        finish(&mut app, q, "done", None, 0.40);
        app.tick_shifts();
        let s = &app.shifts[0];
        assert!(s.spent() <= s.max_usd, "{} spent of {}", s.spent(), s.max_usd);
        assert_eq!(s.state, ShiftState::Done);
    }

    /// A task that costs far more than guessed: the next one doesn't start,
    /// the shift pauses and says why, and the Claude run was given a ceiling.
    #[test]
    fn a_task_that_costs_more_than_guessed_holds_the_next_one_back() {
        let (mut app, ids, room) = setup();
        let now = crate::mail::now_secs();
        app.job_costs.push(crate::spend::JobCost { job: 70_001, agent_id: ids[1], cost: 0.20, tokens: 9_000, ..Default::default() });
        let id = app.plan_shift("Two posts", room, ids[0], now + 3600, 5, 1.00).unwrap();
        let plan_job = app.shifts[0].plan_job.unwrap();
        let h = handle(&app, ids[1]);
        finish(&mut app, plan_job, &format!("{{\"tasks\": [{{\"title\": \"A\", \"owner\": \"@{h}\"}}, {{\"title\": \"B\", \"owner\": \"@{h}\"}}]}}"), None, 0.0);
        app.tick_shifts();
        app.shifts[0].second_opinion = false;
        app.start_shift(id).unwrap();
        let qa = app.shifts[0].tasks[0].job.unwrap();
        finish(&mut app, qa, "A, long", None, 0.90);
        app.tick_shifts();
        let s = &app.shifts[0];
        assert_eq!(s.tasks[1].state, TaskState::Todo, "B would pass the limit: it doesn't start");
        assert_eq!(s.state, ShiftState::Paused);
        assert!(s.spent() <= s.max_usd);
    }

    /// Agents with no known price (DeepSeek here) are held to the token
    /// limit, not counted as $0; Claude runs are given a ceiling.
    #[test]
    fn unpriced_agents_are_held_to_the_token_limit_and_claude_runs_get_a_ceiling() {
        let (mut app, ids, room) = setup();
        let now = crate::mail::now_secs();
        for k in [1, 2] {
            app.agents[k].provider = Provider::DeepSeek;
        }
        assert!(!app.price_known(ids[1], "") && app.price_known(ids[0], ""));
        let id = app.plan_shift("Two notes", room, ids[0], now + 3600, 5, 5.0).unwrap();
        app.shifts[0].max_tokens = 500_000;
        let plan_job = app.shifts[0].plan_job.unwrap();
        let (h1, h2, h0) = (handle(&app, ids[1]), handle(&app, ids[2]), handle(&app, ids[0]));
        finish(&mut app, plan_job, &format!("{{\"tasks\": [{{\"title\": \"A\", \"owner\": \"@{h1}\"}}, {{\"title\": \"B\", \"owner\": \"@{h2}\"}}, {{\"title\": \"C\", \"owner\": \"@{h0}\"}}]}}"), None, 0.0);
        app.tick_shifts();
        app.shifts[0].second_opinion = false;
        app.start_shift(id).unwrap();
        let st = |app: &App| app.shifts[0].tasks.iter().map(|t| t.state).collect::<Vec<_>>();
        assert_eq!(st(&app), vec![TaskState::Running, TaskState::Todo, TaskState::Running], "A fits the tokens, B would not; C is priced and fits the dollars");
        let qc = app.shifts[0].tasks[2].job.unwrap();
        let ceiling = *app.job_budgets.get(&qc).expect("the Claude task has a ceiling");
        assert!(ceiling > 0.0 && ceiling <= 5.0, "{ceiling}");
        assert!(crate::engines::claude::budget_args(ceiling).contains(&"--max-budget-usd".to_string()));
        // A used 450k tokens with no price: B can't start, and the shift says so
        let qa = app.shifts[0].tasks[0].job.unwrap();
        finish(&mut app, qa, "A", None, 0.0);
        app.job_costs.push(crate::spend::JobCost { job: qa, agent_id: ids[1], tokens: 450_000, unknown_tokens: 450_000, unpriced: true, ..Default::default() });
        app.tick_shifts();
        assert_eq!(app.shifts[0].tasks[0].tokens, 450_000);
        assert_eq!(app.shifts[0].tasks[1].state, TaskState::Todo);
        finish(&mut app, qc, "C", None, 0.10);
        app.tick_shifts();
        let s = &app.shifts[0];
        assert_eq!(s.state, ShiftState::Paused);
        assert!(s.why.as_deref().unwrap().contains("tokens"), "{:?}", s.why);
        assert!(s.tokens_used() <= s.max_tokens);
    }

}
