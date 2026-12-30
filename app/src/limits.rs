//! Plan limits: a job stopped by a usage limit waits for the limit to reset,
//! then carries on by itself. It stays first in its agent's queue with the
//! time it waits for, so closing Rookery loses nothing: a time that passed
//! meanwhile is picked up at the next start.
//!
//! Only a limit that ends by itself is waited for. An empty balance, a spend
//! limit or a refusal still fails at once, and a backup model is still tried
//! first. The night shift has its own waiting (it has a deadline to keep).

use crate::fallback::{classify, refusal, Why};
use crate::model::{App, MsgKind, QueueState, SessionState, Speaker};

/// How often to look again when the engine doesn't say when its limit resets.
const LOOK_AGAIN: i64 = 15 * 60;
/// The most times one job waits. Without a known time that is five hours,
/// the longest a session limit lasts.
const TRIES: u8 = 20;
/// A reset further off than this is a misread, not a plan's limit.
const FURTHEST: i64 = 32 * 86_400;
/// Start a little after the reset: engines print it to the minute.
const MARGIN: i64 = 30;

const PICK_UP: &str = "(A usage limit stopped you while you were working on this. Pick up where you left off: check what is already done before doing it again.)";

/// The clock time an engine gives: Claude's "resets 3:45pm" and "resets Dec
/// 28, 3pm", Codex's "try again at 3:05 PM" and "try again at Dec 28th, 2026
/// 3:05 PM". Both print the Mac's own time zone.
pub fn clock_at(err: &str, now: i64) -> Option<i64> {
    let l = err.to_lowercase();
    let from = ["try again at ", "resets at ", "resets "].iter().find_map(|w| l.find(w).map(|p| p + w.len()))?;
    const MON: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let (mut mon, mut day, mut year, mut bare) = (None, None, None, None);
    let mut time = None;
    for w in l[from..].split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).take(6) {
        let w = w.trim_end_matches(['.', ')', ';']);
        let digits: String = w.chars().take_while(|c| c.is_ascii_digit()).collect();
        let half = if w.ends_with("am") { Some(0) } else if w.ends_with("pm") { Some(12) } else { None };
        if let (true, Some(h)) = (digits.is_empty(), half) {
            // "3:05 PM": the half of the day is a word of its own
            time = bare.take().map(|(a, b)| (a, b, h));
            break;
        }
        if digits.is_empty() {
            match MON.iter().position(|m| w.starts_with(m)) {
                Some(m) => mon = Some(m as i32),
                None if w == "at" => {}
                None => break,
            }
            continue;
        }
        let n: i32 = digits.parse().ok()?;
        let min: i32 = w[digits.len()..].strip_prefix(':').and_then(|m| m.get(..2)).and_then(|m| m.parse().ok()).unwrap_or(0);
        if let Some(h) = half {
            time = Some((n, min, h));
            break;
        }
        if w.contains(':') {
            bare = Some((n, min));
        } else if mon.is_some() && day.is_none() {
            day = Some(n);
        } else if n > 2000 {
            year = Some(n);
        } else {
            break;
        }
    }
    let (h, min, half) = time?;
    if !(1..=12).contains(&h) || !(0..60).contains(&min) {
        return None;
    }
    let hour = h % 12 + half;
    let t = crate::routines::local(now);
    let make = |y: i32, m: i32, d: i32| crate::routines::make_local(y, m, d, hour, min);
    match (mon, day) {
        (Some(m), Some(d)) => {
            let at = make(year.map_or(t.year, |y| y - 1900), m, d);
            // "Jan 2" said in December
            Some(if year.is_none() && at < now - 180 * 86_400 { make(t.year + 1, m, d) } else { at }).filter(|a| *a > now)
        }
        _ => {
            let at = make(t.year, t.mon, t.mday);
            if at > now {
                Some(at)
            } else if now - at < 600 {
                // printed to the minute, read a moment later: it is now
                Some(now + 1)
            } else {
                Some(make(t.year, t.mon, t.mday + 1))
            }
        }
    }
}

/// Words of a plan limit that ends by itself, for an engine that gives no
/// time. Money problems don't end by waiting.
fn plan_limit(err: &str) -> bool {
    let t = err.to_lowercase();
    let limit = t.contains("usage limit") || t.contains("limit reached") || ((t.contains("hit your") || t.contains("reached your")) && t.contains("limit"));
    limit && !["credit", "billing", "spend", "balance", "quota"].iter().any(|w| t.contains(w))
}

impl App {
    /// The engine said when a limit resets, for the job it is running. The
    /// soonest counts: a job tried on two models can go on with either.
    pub fn note_reset(&mut self, qid: u64, at: i64) {
        let now = crate::mail::now_secs();
        if at > now && at < now + FURTHEST {
            let t = self.limit_resets.entry(qid).or_insert(at);
            *t = at.min(*t);
        }
    }

    /// A job failed with `err` and no backup model took it: when a limit that
    /// ends by itself is behind it, the job waits for that. True when it waits.
    pub fn wait_for_limit(&mut self, i: usize, qid: u64, room: Option<u64>, err: &str) -> bool {
        let known = self.limit_resets.remove(&qid);
        let shift = self.shifts.iter().any(|s| s.plan_job == Some(qid) || s.tasks.iter().any(|t| t.job == Some(qid)));
        if shift || refusal(err) {
            return false;
        }
        let limit = matches!(classify(err), Some(Why::RateLimit | Why::Quota));
        // on a backup, whatever stopped that one: its own model's limit still ends
        let moved = self.agents[i].on_backup.as_ref().is_some_and(|h| h.job == qid && h.step > 0);
        if !limit && !(moved && known.is_some()) {
            return false;
        }
        let now = crate::mail::now_secs();
        let (at, sure) = match known {
            Some(t) => (t, true),
            None if plan_limit(err) => (now + LOOK_AGAIN, false),
            None => return false,
        };
        let Some(tries) = self.agents[i].queue.iter().find(|q| q.id == qid).map(|q| q.limit_tries).filter(|t| *t < TRIES) else { return false };
        // back on its own model, keeping one picked for this job alone
        if self.agents[i].on_backup.as_ref().is_some_and(|h| h.job == qid && h.step == 0) {
            let m = self.agents[i].model.clone();
            self.job_models.insert(qid, m);
        }
        self.back_home(i);
        let (id, name) = (self.agents[i].id, self.agents[i].name.clone());
        let engine = self.provider_name(self.agents[i].provider, self.agents[i].endpoint);
        let when = crate::routines::label(at, now);
        let wait = if sure { format!("waiting for {engine}'s limit to reset, {when}") } else { format!("waiting for {engine}'s limit to reset; next try {when}") };
        let a = &mut self.agents[i];
        if let Some(q) = a.queue.iter_mut().find(|q| q.id == qid) {
            q.state = QueueState::Waiting;
            q.started = 0;
            q.error = None;
            q.wait = Some(wait.clone());
            q.wait_since = 0;
            q.limit_until = at + MARGIN;
            q.limit_tries = tries + 1;
            let task = a.prompts.get(&qid).cloned().unwrap_or_else(|| q.text.clone());
            if !task.starts_with(PICK_UP) {
                a.prompts.insert(qid, format!("{PICK_UP}\n\n{task}"));
            }
        }
        // not working while it waits: undo, and new messages, go on as usual
        a.session = SessionState::Ready;
        self.activity.clear(id);
        self.flows_paused(id, Some(format!("{name} is {wait}.")));
        // looking again every quarter of an hour isn't news each time
        if sure || tries == 0 {
            let text = if sure {
                format!("{engine} reached its usage limit. This job waits for the reset, {when}, then carries on by itself.")
            } else {
                format!("{engine} reached its usage limit and didn't say when it resets. This job tries again every 15 minutes.")
            };
            self.tell(i, room, text.clone());
            self.notice(crate::notify::Kind::Limit, Some(i), format!("{name} is waiting for a usage limit"), &text);
        }
        true
    }

    /// The job agent `i` is on, or would start next.
    fn next_job(&self, i: usize) -> Option<&crate::model::QueueItem> {
        let q = &self.agents[i].queue;
        q.iter().find(|q| q.state == QueueState::Running).or_else(|| q.iter().find(|q| q.state == QueueState::Waiting))
    }

    /// The job waiting for a limit that agent `i` would do next.
    pub fn limit_waiting(&self, i: usize) -> Option<&crate::model::QueueItem> {
        self.next_job(i).filter(|q| q.limit_until > 0)
    }

    /// The gate in front of every run. True: the next job still waits.
    pub(crate) fn limit_gate(&mut self, i: usize) -> bool {
        let Some((qid, until)) = self.limit_waiting(i).map(|q| (q.id, q.limit_until)) else { return false };
        if until > crate::mail::now_secs() {
            let a = &mut self.agents[i];
            if let Some(q) = a.queue.iter_mut().find(|q| q.id == qid) {
                q.state = QueueState::Waiting;
            }
            a.session = SessionState::Ready;
            return true;
        }
        self.end_wait(i, qid);
        false
    }

    /// Every frame: an agent whose wait is over goes back to work. One the
    /// person paused, stopped or held stays that way.
    pub fn tick_limits(&mut self) {
        let now = crate::mail::now_secs();
        for i in 0..self.agents.len() {
            let a = &self.agents[i];
            if a.session == SessionState::Ready && !a.queue_paused && a.provider.is_real() && self.limit_waiting(i).is_some_and(|q| q.limit_until <= now) {
                self.agents[i].session = SessionState::Working;
            }
        }
    }

    fn end_wait(&mut self, i: usize, qid: u64) {
        let id = self.agents[i].id;
        if let Some(q) = self.agents[i].queue.iter_mut().find(|q| q.id == qid) {
            q.limit_until = 0;
            q.wait = None;
        }
        self.backup_cooldown.remove(&id);
        self.flows_paused(id, None);
    }

    /// "Try now": the person thinks the limit is gone, or picked another model.
    pub fn limit_try_now(&mut self, i: usize) {
        let Some(qid) = self.limit_waiting(i).map(|q| q.id) else { return };
        self.end_wait(i, qid);
        self.agents[i].queue_paused = false;
        self.agents[i].session = SessionState::Working;
        self.say("Trying again");
    }

    /// "Don't wait": the job ends here, as it would have without the wait.
    pub fn limit_give_up(&mut self, i: usize, qid: u64) {
        self.end_wait(i, qid);
        self.end_job(i, qid, "Stopped by you while it waited for a usage limit.".into());
        self.push_engine_message(i, Speaker::System, MsgKind::Note, "You stopped the job that was waiting for a usage limit. What it did so far is kept.".into());
        self.say("Job stopped");
    }
}

/// Above the message box: what the agent waits for, and the two ways out.
pub fn wait_row(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let Some((qid, text)) = app.limit_waiting(idx).map(|q| (q.id, crate::secondop::capital(q.wait.as_deref().unwrap_or("waiting for a limit to reset")))) else { return };
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(text).color(crate::theme::FOG()).size(crate::theme::ts(14.0)));
        if crate::widgets::quiet(ui, "Try now").clicked() {
            app.limit_try_now(idx);
        }
        if crate::widgets::quiet(ui, "Don't wait").on_hover_text("End this job; the rest of the queue carries on").clicked() {
            app.limit_give_up(idx, qid);
        }
    });
    ui.add_space(4.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::engine_run::engine_tests::{claude_agent_for, fake_claude_for};
    use crate::routines::make_local;

    fn at(y: i32, mon: i32, d: i32, h: i32, m: i32) -> i64 {
        make_local(y - 1900, mon - 1, d, h, m)
    }

    #[test]
    fn the_clock_times_claude_and_codex_print_are_read() {
        let now = at(2026, 12, 26, 13, 20);
        for (said, want) in [
            ("You've hit your session limit \u{b7} resets 3:45pm (Europe/Vienna)", at(2026, 12, 26, 15, 45)),
            ("You've hit your session limit \u{b7} resets 4pm", at(2026, 12, 26, 16, 0)),
            ("resets 12am (UTC)", at(2026, 12, 27, 0, 0)),
            ("You've hit your weekly limit \u{b7} resets Dec 28, 3pm (Europe/Vienna)", at(2026, 12, 28, 15, 0)),
            ("resets Jan 2, 2027, 9:30am", at(2027, 1, 2, 9, 30)),
            ("resets Jan 2, 9am", at(2027, 1, 2, 9, 0)),
            ("You\u{2019}ve hit your usage limit. Try again at 3:05 PM.", at(2026, 12, 26, 15, 5)),
            ("Visit https://chatgpt.com/settings/usage to purchase more credits or try again at Dec 28th, 2026 3:05 PM.", at(2026, 12, 28, 15, 5)),
            // this morning's time means tomorrow's
            ("resets 9am", at(2026, 12, 27, 9, 0)),
        ] {
            assert_eq!(crate::nightshift::reset_at(said, now), Some(want), "{said}");
        }
        // printed to the minute and read seconds later: now, not tomorrow
        assert_eq!(clock_at("try again at 1:20 PM", now + 20), Some(now + 21));
        for said in ["Try again later.", "the usage limit resets soon", "resets after 3 tries", "resets 25pm", "it resets the 3 counters"] {
            assert_eq!(clock_at(said, now), None, "{said}");
        }
    }

    #[test]
    fn money_problems_are_not_waited_for() {
        assert!(plan_limit("You\u{2019}ve hit your usage limit. Try again later."));
        for e in ["You've hit your monthly spend limit", "Your credit balance is too low", "insufficient_quota", "You've hit your usage limit. Visit x to purchase more credits"] {
            assert!(!plan_limit(e), "{e}");
        }
    }

    fn working(tag: &str) -> (App, usize, std::path::PathBuf) {
        let dir = fake_claude_for(tag);
        for f in std::fs::read_dir(&dir).unwrap().flatten() {
            let _ = std::fs::remove_file(f.path());
        }
        let mut app = App::demo();
        app.shifts.clear();
        let i = claude_agent_for(&mut app, &dir);
        app.selected = i;
        app.pending.clear();
        app.agents[i].draft = "Plan the launch".into();
        (app, i, dir)
    }

    fn run(app: &mut App) {
        let start = std::time::Instant::now();
        app.poll_engines();
        while app.engines_busy() && start.elapsed().as_secs() < 20 {
            app.tick_time(0.016);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!app.engines_busy());
    }

    /// A job put in the queue as running, with no engine behind it.
    fn stopped_job(app: &mut App, i: usize, qid: u64) {
        app.agents[i].queue = vec![crate::model::QueueItem { id: qid, text: "Plan".into(), state: QueueState::Running, ..Default::default() }];
        app.agents[i].session = SessionState::Working;
    }

    #[test]
    fn a_job_that_meets_a_limit_waits_for_the_reset_then_carries_on_and_both_parts_can_be_undone() {
        let (mut app, i, dir) = working("limit1");
        crate::changes::set_root(dir.join("..").join("snapshots-limit1"));
        app.agents[i].model = "limit-once".into();
        app.send_composer();
        let now = crate::mail::now_secs();
        run(&mut app);
        let q = app.limit_waiting(i).expect("it waits").clone();
        assert!((now + 7200..now + 7260).contains(&q.limit_until), "until the time Claude gave");
        assert!(q.state == QueueState::Waiting && q.error.is_none() && q.wait.as_deref().unwrap().starts_with("waiting for Claude"), "{:?}", q.wait);
        assert!(app.agents[i].session == SessionState::Ready);
        assert!(crate::home::job_line(&app, i).starts_with("Waiting for Claude"));
        let said = |app: &App| app.agents[i].messages.iter().map(|m| m.text.clone()).collect::<Vec<_>>().join("\n");
        assert!(said(&app).contains("then carries on by itself") && !said(&app).contains("You have hit your"), "{}", said(&app));
        assert_eq!(app.agents[i].queue.iter().filter(|q| q.state == QueueState::Done).count(), 0, "not failed");
        // time passes, but not enough
        for _ in 0..5 {
            app.tick_time(0.5);
        }
        assert!(app.runs.is_empty() && app.limit_waiting(i).is_some());
        assert!(app.next_wake().is_some(), "Rookery wakes itself for it");
        // the reset
        app.agents[i].queue.iter_mut().find(|x| x.id == q.id).unwrap().limit_until = now - 1;
        app.tick_time(0.016);
        run(&mut app);
        let done = app.agents[i].queue.iter().find(|x| x.id == q.id).unwrap();
        assert!(done.state == QueueState::Done && done.error.is_none() && !done.answer.is_empty());
        assert!(done.wait.is_none() && done.limit_until == 0);
        let prompt = std::fs::read_to_string(dir.join("prompt.txt")).unwrap();
        assert!(prompt.contains("Pick up where you left off") && prompt.contains("Plan the launch"), "{prompt}");
        assert!(std::fs::read_to_string(dir.join("args.txt")).unwrap().contains("sess-limit"), "in the same conversation");
        // two cards, each with a copy of its own
        let runs: Vec<(u64, u64)> = app.agents[i].messages.iter().filter(|m| m.kind == MsgKind::Changes).filter_map(|m| crate::changes::parse_tag(&m.text)).collect();
        assert_eq!(runs.len(), 2);
        let files = |r: (u64, u64)| crate::changes::load(r.0, r.1).unwrap().files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
        assert_eq!(files(runs[0]), ["part1.txt"]);
        assert!(files(runs[1]).contains(&"prompt.txt".to_string()) && !files(runs[1]).contains(&"part1.txt".to_string()));
        assert!(crate::changes::undo(runs[0].0, runs[0].1, None, false).is_ok());
        assert!(!dir.join("part1.txt").exists());
    }

    #[test]
    fn the_wait_survives_a_restart_and_new_work_lines_up_behind_it() {
        let (mut app, i, _) = working("limit2");
        stopped_job(&mut app, i, 900);
        let id = app.agents[i].id;
        app.note_reset(900, crate::mail::now_secs() + 3600);
        assert!(app.wait_for_limit(i, 900, None, "You've hit your session limit"));
        // a routine's job waits behind it instead of meeting the same limit
        app.enqueue_task(id, "Morning check", "Routine").unwrap();
        assert!(app.agents[i].queue[1].state == QueueState::Waiting && app.agents[i].session == SessionState::Ready);
        let saved = serde_json::to_string(&crate::persist::Persist::from_app(&app)).unwrap();
        let back: crate::persist::Persist = serde_json::from_str(&saved).unwrap();
        let mut b = App::demo();
        back.apply(&mut b);
        let j = b.agents.iter().position(|a| a.id == id).unwrap();
        assert!(b.limit_waiting(j).is_some() && b.agents[j].session == SessionState::Ready);
        b.tick_limits();
        assert!(b.agents[j].session == SessionState::Ready, "not yet");
        b.agents[j].queue[0].limit_until = crate::mail::now_secs() - 60;
        b.tick_limits();
        assert!(b.agents[j].session == SessionState::Working, "its time passed while Rookery was closed");
    }

    #[test]
    fn a_held_or_paused_agent_stays_put_when_the_limit_resets() {
        let (mut app, i, _) = working("limit3");
        stopped_job(&mut app, i, 900);
        app.note_reset(900, crate::mail::now_secs() + 3600);
        assert!(app.wait_for_limit(i, 900, None, "usage limit reached"));
        app.agents[i].queue[0].limit_until = 1;
        app.agents[i].queue_paused = true;
        app.tick_limits();
        assert!(app.agents[i].session == SessionState::Ready);
        app.agents[i].queue_paused = false;
        app.agents[i].session = SessionState::Stopped;
        app.tick_limits();
        assert!(app.agents[i].session == SessionState::Stopped);
    }

    #[test]
    fn dont_wait_ends_the_job_and_tells_whoever_waits_for_it() {
        let (mut app, i, _) = working("limit4");
        stopped_job(&mut app, i, 900);
        app.flow_jobs.insert(900, Default::default());
        app.note_reset(900, crate::mail::now_secs() + 3600);
        assert!(app.wait_for_limit(i, 900, None, "usage limit reached"));
        assert!(!app.flow_jobs[&900].done, "a workflow keeps waiting with it");
        // Cancel in Work is the same as Don't wait
        let id = app.agents[i].id;
        app.work_cancel(id, 900);
        assert!(app.limit_waiting(i).is_none());
        assert!(app.flow_jobs[&900].done && app.flow_jobs[&900].error.is_some());
        assert!(app.agents[i].queue[0].state == QueueState::Done && app.agents[i].session == SessionState::Ready);
    }

    #[test]
    fn try_now_and_resume_start_it_at_once() {
        let (mut app, i, _) = working("limit5");
        for resume in [false, true] {
            stopped_job(&mut app, i, 900);
            app.note_reset(900, crate::mail::now_secs() + 3600);
            assert!(app.wait_for_limit(i, 900, None, "usage limit reached"));
            assert!(app.limit_gate(i) || app.limit_waiting(i).is_some());
            if resume {
                app.agents[i].session = SessionState::Stopped;
                app.resume_agent();
            } else {
                app.limit_try_now(i);
            }
            assert!(!app.limit_gate(i) && app.agents[i].session == SessionState::Working, "resume: {resume}");
        }
    }

    #[test]
    fn only_a_limit_that_ends_by_itself_is_waited_for_and_not_for_ever() {
        let (mut app, i, _) = working("limit6");
        for err in ["npm run build exited with code 1", "Your credit balance is too low (billing)", "API Error: 429 Too Many Requests", "flagged under our usage policies; usage limit reached"] {
            stopped_job(&mut app, i, 900);
            assert!(!app.wait_for_limit(i, 900, None, err), "{err}");
        }
        // no time given: every 15 minutes, a set number of times, said once
        stopped_job(&mut app, i, 900);
        let notes = |app: &App| app.agents[i].messages.iter().filter(|m| m.text.contains("tries again every 15 minutes")).count();
        let mut times = 0;
        while app.wait_for_limit(i, 900, None, "You've hit your usage limit. Try again later.") {
            times += 1;
            assert!(times <= 50);
        }
        assert_eq!((times, notes(&app)), (TRIES as i32, 1));
    }

    #[test]
    fn when_the_backup_fails_too_the_job_waits_for_its_own_models_reset() {
        use crate::fallback::Backup;
        use crate::providers::Provider;
        let (mut app, i, _) = working("limit7");
        app.agents[i].model = "own".into();
        app.agents[i].backups = vec![Backup { provider: Provider::OpenRouter, endpoint: 0, model: "other".into() }];
        stopped_job(&mut app, i, 900);
        let at = crate::mail::now_secs() + 3600;
        app.note_reset(900, at);
        assert!(app.try_backup(i, 900, None, "You've hit your session limit"), "the backup goes first");
        app.agents[i].queue[0].state = QueueState::Running;
        let broke = "OpenRouter: insufficient credits";
        assert!(!app.try_backup(i, 900, None, broke));
        assert!(app.wait_for_limit(i, 900, None, broke));
        assert_eq!(app.agents[i].queue[0].limit_until, at + MARGIN);
        assert!(app.agents[i].model == "own" && app.agents[i].on_backup.is_none());
        let id = app.agents[i].id;
        app.limit_try_now(i);
        assert!(!app.backup_cooldown.contains_key(&id), "its own model is tried again, not the backup");
    }
}
