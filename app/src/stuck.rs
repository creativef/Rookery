// Rookery — noticing an agent that is going nowhere.
//
// While a job runs, Rookery watches what the engine does (the same events the
// room shows) and notices four ways of going nowhere:
// - the same action with the same result, again and again;
// - going back and forth between two actions that change nothing;
// - the same error, whatever it tried;
// - no sign of life for a long time, with nothing running and nothing
//   waiting on the person.
// Long honest work doesn't count: a command still running (a build, a big
// download), waiting on an approval or a sign-in, and checking on something
// that is making progress ("still building", "42%").
// When it notices, the job is paused with its work kept, and the person
// chooses: Continue, Give it a hint, or Stop. Nothing here calls a model.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// How quickly to call a job stuck.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sense {
    /// Only when it's plain: more repeats, a longer quiet.
    Patient,
    #[default]
    Normal,
    /// Sooner, for jobs that should be quick.
    Quick,
}

impl Sense {
    pub fn label(self) -> &'static str {
        match self {
            Sense::Patient => "Patient",
            Sense::Normal => "Normal",
            Sense::Quick => "Quick",
        }
    }
    /// The same thing this many times in a row counts as going in circles.
    fn repeats(self) -> usize {
        match self {
            Sense::Patient => 7,
            Sense::Normal => 5,
            Sense::Quick => 3,
        }
    }
    /// Quiet this long, with nothing running, counts as stuck (seconds).
    fn quiet(self) -> i64 {
        match self {
            Sense::Patient => 40 * 60,
            Sense::Normal => 20 * 60,
            Sense::Quick => 10 * 60,
        }
    }
    /// One command running this long without a word (seconds): far longer,
    /// since builds and downloads take time.
    fn quiet_running(self) -> i64 {
        match self {
            Sense::Patient => 4 * 3600,
            Sense::Normal => 2 * 3600,
            Sense::Quick => 3600,
        }
    }
}

/// The person's settings: on unless switched off, and how quick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(default = "yes")]
    pub on: bool,
    #[serde(default)]
    pub sense: Sense,
}

fn yes() -> bool {
    true
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { on: true, sense: Sense::Normal }
    }
}

/// Why a job was paused, in plain words for the card.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    Repeat { action: String, times: usize },
    BackAndForth { a: String, b: String, times: usize },
    SameError { error: String, times: usize },
    Quiet { minutes: i64, running: Option<String> },
}

impl Why {
    pub fn say(&self) -> String {
        match self {
            Why::Repeat { action, times } => format!("It did the same thing {times} times and got the same answer each time: {}.", quoted(action)),
            Why::BackAndForth { a, b, times } => format!("It went back and forth {times} times between {} and {}, and nothing changed.", quoted(a), quoted(b)),
            Why::SameError { error, times } => format!("It hit the same error {times} times: {}.", quoted(error)),
            Why::Quiet { minutes, running: Some(cmd) } => format!("{} has been running for {minutes} minutes without a word.", quoted(cmd)),
            Why::Quiet { minutes, running: None } => format!("Nothing has happened for {minutes} minutes, and it isn't waiting on you."),
        }
    }
    pub fn short(&self) -> &'static str {
        match self {
            Why::Repeat { .. } => "doing the same thing over and over",
            Why::BackAndForth { .. } => "going back and forth",
            Why::SameError { .. } => "hitting the same error",
            Why::Quiet { .. } => "gone quiet",
        }
    }
}

fn quoted(s: &str) -> String {
    format!("\u{201c}{}\u{201d}", crate::model::shorten(s.trim(), 90))
}

#[derive(Clone, Debug)]
struct Step {
    action: String,
    /// Filled in when the action's result comes: (failed, the result, made comparable).
    result: Option<(bool, String)>,
    raw_error: String,
}

/// One running job's recent history. Not saved: a new run starts fresh.
#[derive(Clone, Debug, Default)]
pub struct Watch {
    steps: VecDeque<Step>,
    /// The action still running, and since when.
    running: Option<(String, i64)>,
    last_life: i64,
}

/// Results that say work is moving: checking on these is honest waiting.
fn progressing(result: &str) -> bool {
    const WORDS: [&str; 14] = ["in progress", "in_progress", "running", "pending", "queued", "waiting", "downloading", "building", "compiling", "installing", "uploading", "processing", "still", "%"];
    WORDS.iter().any(|w| result.contains(w))
}

/// Actions that are made to be repeated: waiting, watching, polling.
fn made_to_repeat(action: &str) -> bool {
    let a = action.to_lowercase();
    ["sleep ", "sleep(", "wait", "watch ", "tail -f", "poll", "until ", "timeout "].iter().any(|w| a.contains(w))
}

/// A result as something to compare: lower case, no numbers (times, ids,
/// counts change), spaces squeezed, the start only.
fn comparable(text: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.to_lowercase().chars() {
        if c.is_ascii_digit() {
            continue;
        }
        if c.is_whitespace() {
            if !space && !out.is_empty() {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
        if out.len() >= 400 {
            break;
        }
    }
    out.trim().to_string()
}

impl Watch {
    pub fn new(now: i64) -> Watch {
        Watch { steps: VecDeque::new(), running: None, last_life: now }
    }

    /// The engine started an action (a command, a file read, a tool).
    pub fn action(&mut self, name: &str, detail: &str, now: i64) {
        let action = if detail.trim().is_empty() { name.trim().to_string() } else { format!("{} {}", name.trim(), detail.trim()) };
        self.running = Some((action.clone(), now));
        self.steps.push_back(Step { action, result: None, raw_error: String::new() });
        while self.steps.len() > 24 {
            self.steps.pop_front();
        }
        self.last_life = now;
    }

    /// The last action's result came back.
    pub fn result(&mut self, failed: bool, text: &str, now: i64) {
        self.running = None;
        self.last_life = now;
        if let Some(s) = self.steps.back_mut().filter(|s| s.result.is_none()) {
            s.result = Some((failed, comparable(text)));
            if failed {
                s.raw_error = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(160).collect();
            }
        }
    }

    /// The engine said something, or waited on the person: alive.
    pub fn alive(&mut self, now: i64) {
        self.last_life = now;
    }

    /// Is it going nowhere? `waiting`: the job waits on the person (an
    /// approval, a sign-in, a question), which is never stuck.
    pub fn check(&self, now: i64, waiting: bool, sense: Sense) -> Option<Why> {
        if waiting {
            return None;
        }
        let n = sense.repeats();
        let done: Vec<&Step> = self.steps.iter().filter(|s| s.result.is_some()).collect();
        // the same action, the same result, n times in a row
        if done.len() >= n {
            let last = &done[done.len() - n..];
            let first = last[0];
            let same = last.iter().all(|s| s.action == first.action && s.result == first.result);
            let (_, res) = first.result.as_ref().unwrap();
            if same && !(made_to_repeat(&first.action) || progressing(res)) {
                return Some(Why::Repeat { action: first.action.clone(), times: n });
            }
        }
        // back and forth: A B A B ... with nothing changing
        let pairs = n.max(3);
        if done.len() >= pairs * 2 {
            let last = &done[done.len() - pairs * 2..];
            let (a, b) = (last[0], last[1]);
            let swings = a.action != b.action && last.iter().enumerate().all(|(k, s)| {
                let like = if k % 2 == 0 { a } else { b };
                s.action == like.action && s.result == like.result
            });
            let moving = last.iter().any(|s| progressing(&s.result.as_ref().unwrap().1) || made_to_repeat(&s.action));
            if swings && !moving {
                return Some(Why::BackAndForth { a: a.action.clone(), b: b.action.clone(), times: pairs });
            }
        }
        // the same error, whatever it tried, among the latest results
        let errors: Vec<&Step> = done.iter().rev().take(n + 2).filter(|s| s.result.as_ref().is_some_and(|r| r.0)).copied().collect();
        if errors.len() >= n {
            let e = &errors[0].result.as_ref().unwrap().1;
            let same = errors.iter().take(n).all(|s| &s.result.as_ref().unwrap().1 == e) && !e.is_empty();
            // the newest results were all this error: nothing in between worked
            let newest_failed = done.iter().rev().take(n).all(|s| s.result.as_ref().is_some_and(|r| r.0));
            if same && newest_failed {
                return Some(Why::SameError { error: errors[0].raw_error.clone(), times: n });
            }
        }
        // quiet
        let quiet = now - self.last_life;
        match &self.running {
            Some((cmd, since)) => {
                if now - since >= sense.quiet_running() && quiet >= sense.quiet_running() {
                    return Some(Why::Quiet { minutes: (now - since) / 60, running: Some(cmd.clone()) });
                }
            }
            None => {
                if quiet >= sense.quiet() {
                    return Some(Why::Quiet { minutes: quiet / 60, running: None });
                }
            }
        }
        None
    }
}

/// The card in the chat: which job, why, and what the person chose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StuckCard {
    pub job: u64,
    /// What it was doing, in plain words.
    pub why: String,
    #[serde(default)]
    pub answered: Option<String>,
}

use crate::model::{App, MsgKind, MsgPart, QueueState, SessionState, Speaker};

/// What a paused workflow run says while it waits.
const PAUSED: &str = "Paused:";

impl App {
    /// The agent has a paused job waiting on the person's choice.
    pub fn is_stuck(&self, i: usize) -> bool {
        self.agents.get(i).is_some_and(|a| a.messages.iter().rev().take(60).any(|m| m.kind == MsgKind::Stuck && matches!(a.parts.get(&m.id), Some(MsgPart::Stuck(c)) if c.answered.is_none())))
    }

    /// Pause a job that is going nowhere: the run stops, the job goes back to
    /// the front of the queue with its conversation kept, and a card asks.
    pub(crate) fn stuck_pause(&mut self, i: usize, qid: u64, room: Option<u64>, why: Why) {
        let agent_id = self.agents[i].id;
        if let Some((mut run, _)) = self.runs.remove(&agent_id) {
            run.stop();
            // what it changed so far is kept, with Undo, like any run
            self.changes_done(agent_id, room);
        }
        self.stuck_watch.remove(&agent_id);
        self.run_skills.remove(&agent_id);
        // memory changes wait for a run that ends well
        self.drop_memory(agent_id);
        let a = &mut self.agents[i];
        if let Some(pos) = a.queue.iter().position(|q| q.id == qid) {
            a.queue[pos].state = QueueState::Waiting;
            let item = a.queue.remove(pos);
            a.queue.insert(0, item);
        }
        a.session = SessionState::Paused;
        let name = a.name.clone();
        let text = format!("{} I paused the job, and what it did so far is kept. You can let it carry on, give it a hint, or stop the job.", why.say());
        let id = self.push_engine_message(i, Speaker::System, MsgKind::Stuck, text.clone());
        self.agents[i].parts.insert(id, MsgPart::Stuck(StuckCard { job: qid, why: why.short().to_string(), answered: None }));
        self.agents[i].unread += 1;
        self.activity.clear(agent_id);
        if let Some(ci) = room.and_then(|cid| self.channels.iter().position(|c| c.id == cid)) {
            self.room_note(ci, format!("{name} paused: it was {}. It waits for you in its chat.", why.short()));
        }
        self.notice(crate::notify::Kind::Approval, Some(i), format!("{name} was going in circles"), &why.say());
        self.flows_paused(agent_id, Some(format!("{name} was {}. It waits for you in {name}'s chat.", why.short())));
    }

    /// Open workflow runs waiting on this agent say why (or stop saying it).
    pub(crate) fn flows_paused(&mut self, agent_id: u64, why: Option<String>) {
        for f in self.flows.iter_mut() {
            let Some(r) = f.runs.last_mut() else { continue };
            if !r.state.open() {
                continue;
            }
            let waits = r.steps.iter().any(|s| s.state == crate::flow::StepState::Running && s.job.is_some_and(|(a, _)| a == agent_id));
            match &why {
                Some(w) if waits => r.result = format!("{PAUSED} {w}"),
                None if r.result.starts_with(PAUSED) => r.result.clear(),
                _ => {}
            }
        }
    }

    fn stuck_card_of(&self, i: usize, msg: u64) -> Option<StuckCard> {
        match self.agents.get(i)?.parts.get(&msg) {
            Some(MsgPart::Stuck(c)) if c.answered.is_none() => Some(c.clone()),
            _ => None,
        }
    }

    fn stuck_answer(&mut self, i: usize, msg: u64, said: &str) {
        if let Some(MsgPart::Stuck(c)) = self.agents[i].parts.get_mut(&msg) {
            c.answered = Some(said.to_string());
        }
    }

    /// Let it carry on, in the same conversation, told why it was paused,
    /// with the person's hint if there is one.
    pub fn stuck_continue(&mut self, i: usize, msg: u64, hint: Option<String>) {
        let Some(card) = self.stuck_card_of(i, msg) else { return };
        let hint = hint.map(|h| h.trim().to_string()).filter(|h| !h.is_empty());
        let a = &mut self.agents[i];
        if let Some(q) = a.queue.iter().find(|q| q.id == card.job) {
            let task = a.prompts.get(&card.job).cloned().unwrap_or_else(|| q.text.clone());
            let nudge = match &hint {
                Some(h) => format!("You were paused because you were {}. The person's hint:\n{}\nTry another way, using the hint.", card.why, crate::guard::quote(h)),
                None => format!("You were paused because you were {}. Don't repeat what didn't work: try another way, or say plainly what blocks you.", card.why),
            };
            a.prompts.insert(card.job, format!("{task}\n\n{nudge}"));
        }
        a.session = SessionState::Working;
        let id = a.id;
        self.stuck_answer(i, msg, if hint.is_some() { "Carrying on, with your hint" } else { "Carrying on" });
        self.flows_paused(id, None);
        self.say(if hint.is_some() { "Carrying on, with your hint" } else { "Carrying on" });
    }

    /// Stop the job: it ends as stopped (a workflow step fails plainly);
    /// what it changed stays, with Undo. The rest of the queue carries on.
    pub fn stuck_stop(&mut self, i: usize, msg: u64) {
        let Some(card) = self.stuck_card_of(i, msg) else { return };
        let why = format!("Stopped by you: it was {}.", card.why);
        self.end_job(i, card.job, why);
        self.stuck_answer(i, msg, "Stopped");
        let id = self.agents[i].id;
        self.flows_paused(id, None);
        self.say("Job stopped");
    }

    /// End a job that isn't running, as failed for `why`: whoever waits for
    /// it hears so, and the rest of the queue carries on.
    pub(crate) fn end_job(&mut self, i: usize, qid: u64, why: String) {
        let a = &mut self.agents[i];
        if let Some(q) = a.queue.iter_mut().find(|q| q.id == qid) {
            q.state = QueueState::Done;
            q.error = Some(why.clone());
            q.ended = crate::mail::now_secs();
        }
        a.prompts.remove(&qid);
        let more = a.queue.iter().any(|q| q.state == QueueState::Waiting);
        a.session = if more { SessionState::Working } else { SessionState::Ready };
        self.note_job_end(qid, Some(why.clone()), None);
        self.flow_job_end(qid, Some(why));
    }
}

/// The card in the chat, with its three choices.
pub fn stuck_card(ui: &mut egui::Ui, app: &mut App, idx: usize, m: &crate::model::Message) {
    use crate::theme::*;
    use crate::widgets::*;
    use egui::{Align, Layout, RichText, Vec2};
    let card = match app.agents[idx].parts.get(&m.id) {
        Some(MsgPart::Stuck(c)) => c.clone(),
        _ => return,
    };
    let open = card.answered.is_none();
    let frame = if open { needs_frame() } else { egui::Frame::none().inner_margin(egui::Margin::symmetric(2.0, 6.0)) };
    let hint_id = egui::Id::new(("stuck-hint", m.id));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
            tile_at(ui, r, crate::icons::Icon::Pause, if open { EMBER() } else { FOG() });
            ui.label(RichText::new("Paused: going in circles").color(if open { EMBER() } else { FOG() }).size(ts(14.0)).family(strong_family()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(&m.time).color(DIM()).size(ts(10.5)));
            });
        });
        ui.add(egui::Label::new(RichText::new(&m.text).color(FOG()).size(ts(11.5))).wrap());
        ui.add_space(4.0);
        match &card.answered {
            None => {
                let mut hint: Option<String> = ui.ctx().data(|d| d.get_temp(hint_id));
                ui.horizontal_wrapped(|ui| {
                    if action(ui, crate::icons::Icon::Play, "Continue", AMBER(), true).on_hover_text("Carry on, told why it was paused").clicked() {
                        app.stuck_continue(idx, m.id, None);
                    }
                    if hint.is_none() && action(ui, crate::icons::Icon::Quill, "Give it a hint", IRIS(), true).clicked() {
                        hint = Some(String::new());
                    }
                    if action(ui, crate::icons::Icon::Stop, "Stop", CORAL(), true).on_hover_text("End this job; the rest of the queue carries on").clicked() {
                        app.stuck_stop(idx, m.id);
                    }
                });
                if let Some(mut h) = hint {
                    ui.add_space(4.0);
                    ui.label(RichText::new("What should it try instead?").color(CREAM()).size(ts(12.0)));
                    ui.add(egui::TextEdit::multiline(&mut h).desired_rows(2).desired_width(f32::INFINITY).hint_text("The key is in Settings, not .env. Or: skip the failing test and say so."));
                    ui.horizontal(|ui| {
                        if ember_action(ui, crate::icons::Icon::Send, "Carry on with this hint").clicked() && !h.trim().is_empty() {
                            app.stuck_continue(idx, m.id, Some(h.clone()));
                            ui.ctx().data_mut(|d| d.remove::<String>(hint_id));
                        }
                        if quiet(ui, "Cancel").clicked() {
                            ui.ctx().data_mut(|d| d.remove::<String>(hint_id));
                        } else if card_open(app, idx, m.id) {
                            ui.ctx().data_mut(|d| d.insert_temp(hint_id, h.clone()));
                        }
                    });
                }
            }
            Some(done) => {
                ui.label(RichText::new(done).color(DIM()).size(ts(11.0)));
            }
        }
    });
}

fn card_open(app: &App, i: usize, msg: u64) -> bool {
    matches!(app.agents[i].parts.get(&msg), Some(MsgPart::Stuck(c)) if c.answered.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(steps: &[(&str, &str, bool, &str)]) -> Watch {
        let mut w = Watch::new(0);
        let mut t = 0;
        for (name, detail, failed, result) in steps {
            t += 20;
            w.action(name, detail, t);
            t += 5;
            w.result(*failed, result, t);
        }
        w
    }

    #[test]
    fn the_same_command_failing_the_same_way_is_noticed() {
        // Claude rerunning the tests without changing anything
        let fail = "FAILED tests/test_price.py::test_vat - AssertionError: assert 19.99 == 20.0\n1 failed, 41 passed in 2.31s";
        let w = run(&[("Bash", "pytest -q", true, fail); 5]);
        let why = w.check(200, false, Sense::Normal).expect("stuck");
        assert!(matches!(why, Why::Repeat { times: 5, .. }), "{why:?}");
        assert!(why.say().contains("pytest -q"));
        // four times is still trying
        let w = run(&[("Bash", "pytest -q", true, fail); 4]);
        assert_eq!(w.check(200, false, Sense::Normal), None);
        // quick notices at three, patient waits for seven
        let w = run(&[("Bash", "pytest -q", true, fail); 3]);
        assert!(w.check(200, false, Sense::Quick).is_some());
        let w = run(&[("Bash", "pytest -q", true, fail); 6]);
        assert_eq!(w.check(200, false, Sense::Patient), None);
    }

    #[test]
    fn the_same_error_whatever_it_tries_is_noticed() {
        // Codex trying different commands that all fail on a missing key
        let e = "Error: OPENAI_API_KEY is not set";
        let w = run(&[("Ran", "node send.js", true, e), ("Ran", "node send.js --retry", true, e), ("Ran", "npm run send", true, e), ("Ran", "node ./scripts/send.js", true, e), ("Ran", "npx tsx send.ts", true, e)]);
        let why = w.check(200, false, Sense::Normal).expect("stuck");
        assert!(matches!(&why, Why::SameError { error, times: 5 } if error.contains("OPENAI_API_KEY")), "{why:?}");
        // the same error, but something in between worked: still trying
        let w = run(&[("Ran", "a", true, e), ("Ran", "b", true, e), ("Ran", "fix", false, "ok"), ("Ran", "c", true, e), ("Ran", "d", true, e), ("Ran", "e", true, e)]);
        assert_eq!(w.check(200, false, Sense::Normal), None);
    }

    #[test]
    fn going_back_and_forth_is_noticed() {
        // editing a file and undoing it, again and again
        let mut steps = Vec::new();
        for _ in 0..5 {
            steps.push(("Edit", "src/price.rs", false, "The file src/price.rs has been updated."));
            steps.push(("Bash", "cargo check", true, "error[E0308]: mismatched types"));
        }
        let w = run(&steps);
        let why = w.check(400, false, Sense::Normal).expect("stuck");
        assert!(matches!(why, Why::BackAndForth { .. } | Why::SameError { .. }), "{why:?}");
        // two files read in turn, with different contents each time: reading, not stuck
        let w = run(&[("Read", "a.md", false, "one"), ("Read", "b.md", false, "two"), ("Read", "a.md", false, "three"), ("Read", "b.md", false, "four"), ("Read", "a.md", false, "five"), ("Read", "b.md", false, "six")]);
        assert_eq!(w.check(200, false, Sense::Normal), None);
    }

    #[test]
    fn honest_long_work_is_never_called_stuck() {
        // a build: one command running for 50 minutes
        let mut w = Watch::new(0);
        w.action("Bash", "cargo build --release", 10);
        assert_eq!(w.check(50 * 60, false, Sense::Normal), None);
        // a big download, an hour in, at Normal
        let mut w = Watch::new(0);
        w.action("Ran", "curl -O https://example.com/model.bin", 10);
        assert_eq!(w.check(70 * 60, false, Sense::Normal), None);
        // checking on CI: the same command, the result says it's moving
        let w = run(&[("Bash", "gh run view 123", false, "in_progress  build  12m"); 8]);
        assert_eq!(w.check(300, false, Sense::Normal), None);
        // waiting with sleep
        let w = run(&[("Bash", "sleep 60 && ls out/", false, "nothing yet"); 8]);
        assert_eq!(w.check(300, false, Sense::Normal), None);
        // a progress count that changes: numbers don't make results differ,
        // the words "%" do say it's moving
        let w = run(&[("Bash", "du -sh downloads", false, "1.2G downloads 42%"); 6]);
        assert_eq!(w.check(300, false, Sense::Normal), None);
        // waiting on the person for an hour: never stuck
        let w = Watch::new(0);
        assert_eq!(w.check(3 * 3600, true, Sense::Quick), None);
        // a long stretch of different work
        let steps: Vec<(String, String)> = (0..30).map(|k| ("Read".to_string(), format!("src/file{k}.rs"))).collect();
        let mut w = Watch::new(0);
        for (k, (n, d)) in steps.iter().enumerate() {
            w.action(n, d, k as i64 * 10);
            w.result(false, &format!("contents {k}"), k as i64 * 10 + 2);
        }
        assert_eq!(w.check(400, false, Sense::Quick), None);
    }

    #[test]
    fn going_quiet_is_noticed_and_a_command_running_gets_far_longer() {
        let w = run(&[("Read", "notes.md", false, "hi")]);
        assert_eq!(w.check(19 * 60, false, Sense::Normal), None);
        let why = w.check(26 * 60, false, Sense::Normal).expect("quiet");
        assert!(matches!(why, Why::Quiet { running: None, .. }));
        let mut w = Watch::new(0);
        w.action("Bash", "npm install", 0);
        assert_eq!(w.check(90 * 60, false, Sense::Normal), None);
        let why = w.check(125 * 60, false, Sense::Normal).expect("a command silent for two hours");
        assert!(why.say().contains("npm install"), "{}", why.say());
        // the engine talking counts as life
        let mut w = run(&[("Read", "notes.md", false, "hi")]);
        w.alive(20 * 60);
        assert_eq!(w.check(30 * 60, false, Sense::Normal), None);
    }

    #[test]
    fn results_that_differ_only_in_numbers_count_as_the_same() {
        assert_eq!(comparable("Error at 12:01:33 id=4421"), comparable("Error at 12:02:10 id=9917"));
        assert_ne!(comparable("no such file"), comparable("permission denied"));
    }
}
