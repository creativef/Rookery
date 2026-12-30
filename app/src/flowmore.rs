// Rookery — workflows, the second part: Repeat steps going round, checks an
// agent decides, and running again from a chosen step.
//
// A Repeat step sits at the head of the part it repeats. Its first link
// ("each round") leads into that part, and the part's last step links back
// into it. Each time a round comes back, the repeat decides: another round,
// done (its second link, "then"), or, at its round limit, a stop for you.
// It never passes silently and never guesses at an unclear answer.

use std::collections::HashSet;

use crate::flow::*;
use crate::model::{App, QueueState};

/// What you choose when a repeat stops for you.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatChoice {
    /// Allow another set of rounds and go on.
    More,
    /// Carry on along "then" with what there is.
    Finish,
    /// Stop the run here.
    Stop,
}

/// Where a finished agent job stands: None while it's still going.
enum Job {
    Answer(String),
    Failed(String),
}

impl App {
    fn flow_job_result(&mut self, job: Option<(u64, u64)>) -> Option<Job> {
        let (agent_id, qid) = job?;
        let gone = !self.agents.iter().any(|a| a.id == agent_id && a.queue.iter().any(|q| q.id == qid && q.state != QueueState::Done));
        let out = self.flow_jobs.get(&qid).cloned();
        let finished = out.as_ref().map(|j| j.done).unwrap_or(false);
        if !finished && !gone {
            return None;
        }
        self.flow_jobs.remove(&qid);
        Some(match out {
            Some(j) if j.done && j.error.is_some() => Job::Failed(j.error.unwrap_or_default()),
            Some(j) if j.done && j.asked_approval => Job::Failed("The agent asked for permission in its thread. Allow it there, then retry this step.".into()),
            Some(j) if j.done && j.text.trim().is_empty() => Job::Failed("The agent finished without an answer.".into()),
            Some(j) if j.done => Job::Answer(j.text.trim().to_string()),
            _ => Job::Failed("The job left the agent's queue before it finished.".into()),
        })
    }

    fn with_repeat(&mut self, fi: usize, id: u64, f: impl FnOnce(&mut StepRun)) {
        if let Some(s) = self.flows[fi].runs.last_mut().and_then(|r| r.step_mut(id)) {
            f(s);
        }
    }

    /// A running repeat: collect its deciding agent's answer, or see whether
    /// its round has come back. True if anything changed.
    pub(crate) fn repeat_tick(&mut self, fi: usize, id: u64) -> bool {
        let Some(run) = self.flows[fi].runs.last().cloned() else { return false };
        let Some(sr) = run.step(id).cloned() else { return false };
        let Some(rr) = sr.repeat.clone() else { return false };
        if rr.judging {
            let Some(res) = self.flow_job_result(sr.job) else { return false };
            match res {
                Job::Failed(e) => self.with_repeat(fi, id, |s| {
                    s.state = StepState::Failed;
                    s.error = e;
                    s.job = None;
                    if let Some(r) = s.repeat.as_mut() {
                        r.judging = false;
                    }
                }),
                Job::Answer(text) => match parse_judge(&text) {
                    Some((met, why)) => self.repeat_after(fi, id, met, why),
                    None => {
                        let short = crate::model::shorten(text.trim(), 200);
                        self.with_repeat(fi, id, |s| s.job = None);
                        self.repeat_needs_you(fi, id, format!("The deciding agent didn't answer with a clear yes or no: \u{201c}{short}\u{201d}. It stopped for you rather than guess."));
                    }
                },
            }
            return true;
        }
        // the round comes back along the link into the repeat
        let Some(back) = run.links.iter().find(|l| l.to == id && is_return(&run.plan, &run.links, l)).copied() else { return false };
        let Some(src) = run.step(back.from) else { return false };
        match src.state {
            StepState::Done => {
                let out = src.output.clone();
                self.round_back(fi, id, out);
                true
            }
            StepState::Skipped => {
                // the round took a path that doesn't come back: once
                // everything inside has settled, the repeat is over
                let body = body_of(&run.links, id);
                let settled = run.steps.iter().filter(|s| body.contains(&s.step_id)).all(|s| matches!(s.state, StepState::Done | StepState::Skipped));
                if !settled {
                    return false;
                }
                self.with_repeat(fi, id, |s| {
                    s.state = StepState::Done;
                    s.branch = None;
                    s.note = "A round went another way and didn't come back, so the repeat ended there.".into();
                });
                true
            }
            _ => false,
        }
    }

    fn round_back(&mut self, fi: usize, id: u64, out: String) {
        let run = self.flows[fi].runs.last().cloned().unwrap();
        let Some(step) = run.plan.iter().find(|p| p.id == id).cloned() else { return };
        let mut rr = run.step(id).and_then(|s| s.repeat.clone()).unwrap_or_default();
        match step.mode {
            RepeatMode::Each => {
                rr.results.push(out);
                let n = rr.items.len();
                if (rr.round as usize) < n {
                    if rr.round >= rr.allowed {
                        let why = format!("Did {} of {n} items: that's its limit of {} rounds.", rr.round, rr.allowed);
                        self.with_repeat(fi, id, |s| s.repeat = Some(rr));
                        self.repeat_needs_you(fi, id, why);
                    } else {
                        let next = rr.items[rr.round as usize].clone();
                        self.next_round(fi, id, rr, next);
                    }
                } else {
                    let all = each_results(&rr);
                    self.with_repeat(fi, id, |s| s.repeat = Some(rr));
                    self.finish_repeat(fi, id, all);
                }
            }
            RepeatMode::Until => {
                rr.last = out.clone();
                if step.op == CheckOp::Agent {
                    let Some(agent_id) = step.agent_id else {
                        return self.with_repeat(fi, id, |s| {
                            s.state = StepState::Failed;
                            s.error = "No agent picked to decide.".into();
                        });
                    };
                    let task = judge_task(&step.value, &out);
                    let name = self.flows[fi].name.clone();
                    match self.enqueue_task(agent_id, &task, &format!("Workflow \u{00b7} {name}")) {
                        Ok(qid) => {
                            self.flow_jobs.insert(qid, JobOut::default());
                            rr.judging = true;
                            self.with_repeat(fi, id, |s| {
                                s.repeat = Some(rr);
                                s.job = Some((agent_id, qid));
                                s.task = task;
                            });
                        }
                        Err(e) => self.with_repeat(fi, id, |s| {
                            s.repeat = Some(rr);
                            s.state = StepState::Failed;
                            s.error = e;
                        }),
                    }
                } else {
                    let met = check_passes(step.op, &step.value, &out);
                    self.with_repeat(fi, id, |s| s.repeat = Some(rr));
                    self.repeat_after(fi, id, met, String::new());
                }
            }
        }
    }

    /// After an "until" decision: finished, another round, or the limit.
    fn repeat_after(&mut self, fi: usize, id: u64, met: bool, why: String) {
        let Some(mut rr) = self.flows[fi].runs.last().and_then(|r| r.step(id)).and_then(|s| s.repeat.clone()) else { return };
        rr.judging = false;
        rr.fix = why;
        self.with_repeat(fi, id, |s| s.job = None);
        if met {
            let last = rr.last.clone();
            self.with_repeat(fi, id, |s| s.repeat = Some(rr));
            self.finish_repeat(fi, id, last);
        } else if rr.round >= rr.allowed {
            let why = format!("Went round {} times and it still isn't met.", rr.allowed);
            self.with_repeat(fi, id, |s| s.repeat = Some(rr));
            self.repeat_needs_you(fi, id, why);
        } else {
            let carry = carry_on(&rr);
            self.next_round(fi, id, rr, carry);
        }
    }

    /// Start the next round: everything inside goes back to waiting.
    fn next_round(&mut self, fi: usize, id: u64, mut rr: RepeatRun, output: String) {
        rr.round += 1;
        rr.why.clear();
        rr.judging = false;
        let r = self.flows[fi].runs.last_mut().unwrap();
        let body = body_of(&r.links, id);
        for s in r.steps.iter_mut().filter(|s| body.contains(&s.step_id)) {
            *s = StepRun::waiting(s.step_id);
        }
        if let Some(s) = r.step_mut(id) {
            s.state = StepState::Running;
            s.output = output;
            s.error.clear();
            s.job = None;
            s.repeat = Some(rr);
        }
    }

    fn finish_repeat(&mut self, fi: usize, id: u64, output: String) {
        self.with_repeat(fi, id, |s| {
            s.state = StepState::Done;
            s.branch = Some(false);
            s.output = output;
            s.error.clear();
            s.job = None;
            if let Some(r) = s.repeat.as_mut() {
                r.why.clear();
            }
        });
    }

    fn repeat_needs_you(&mut self, fi: usize, id: u64, why: String) {
        self.with_repeat(fi, id, |s| {
            s.state = StepState::Approval;
            if let Some(r) = s.repeat.as_mut() {
                r.judging = false;
                r.why = why;
            }
        });
        let name = self.flows[fi].name.clone();
        self.say(format!("\u{201c}{name}\u{201d} needs you: a repeat stopped"));
    }

    /// Your answer when a repeat stopped for you.
    pub fn answer_repeat(&mut self, fi: usize, id: u64, choice: RepeatChoice) {
        let Some(run) = self.flows.get(fi).and_then(|f| f.runs.last()).cloned() else { return };
        let Some(sr) = run.step(id).cloned() else { return };
        let (Some(rr), Some(step)) = (sr.repeat.clone(), run.plan.iter().find(|p| p.id == id).cloned()) else { return };
        if sr.state != StepState::Approval {
            return;
        }
        match choice {
            RepeatChoice::Stop => {
                self.answer_flow_approval_inner(fi, id);
                return;
            }
            RepeatChoice::Finish => {
                let out = if step.mode == RepeatMode::Each { each_results(&rr) } else { rr.last.clone() };
                self.finish_repeat(fi, id, out);
            }
            RepeatChoice::More => {
                let mut rr = rr;
                rr.allowed += step.rounds.clamp(1, MAX_REPEAT) as u32;
                let next = match step.mode {
                    RepeatMode::Each => match rr.items.get(rr.round as usize) {
                        Some(i) => i.clone(),
                        None => {
                            let out = each_results(&rr);
                            self.with_repeat(fi, id, |s| s.repeat = Some(rr));
                            self.finish_repeat(fi, id, out);
                            self.resume_run(fi);
                            return;
                        }
                    },
                    RepeatMode::Until => carry_on(&rr),
                };
                self.next_round(fi, id, rr, next);
            }
        }
        self.resume_run(fi);
    }

    /// Your answer when an agent's yes-or-no was unclear: the yes path, the
    /// no path, or stop.
    pub fn answer_check(&mut self, fi: usize, id: u64, choice: Option<bool>) {
        let Some(run) = self.flows.get(fi).and_then(|f| f.runs.last()).cloned() else { return };
        if run.step(id).map(|s| s.state) != Some(StepState::Approval) {
            return;
        }
        let Some(yes) = choice else {
            self.answer_flow_approval_inner(fi, id);
            return;
        };
        let input = input_of(&run, id);
        self.with_repeat(fi, id, |s| {
            s.state = StepState::Done;
            s.branch = Some(yes);
            s.output = input;
            s.error.clear();
            s.note = format!("You chose {}.", if yes { "yes" } else { "no" });
        });
        self.resume_run(fi);
    }

    fn resume_run(&mut self, fi: usize) {
        if let Some(r) = self.flows[fi].runs.last_mut() {
            if r.state.open() {
                r.state = RunState::Running;
            }
        }
        self.tick_flows();
    }

    // ------------------------------------------------------------ run again

    /// The steps whose saved answers a run from `step_id` would reuse that
    /// have changed since that run: their answers come from the old version.
    pub fn rerun_changes(&self, fi: usize, step_id: u64) -> Vec<String> {
        let Some(f) = self.flows.get(fi) else { return Vec::new() };
        let Some(last) = f.last_run() else { return Vec::new() };
        let scope = rerun_scope(&f.links, step_id, false);
        let mut out = Vec::new();
        for s in f.steps.iter().filter(|s| s.kind.runs() && !scope.contains(&s.id)) {
            let was = last.plan.iter().find(|p| p.id == s.id);
            let reused = last.step(s.id).is_some_and(|r| r.state == StepState::Done);
            if reused && was.map(|w| crate::flowshare::same_settings(w, s)) != Some(true) {
                out.push(s.name.clone());
            }
        }
        out
    }

    /// Run again from a step (or only that step), reusing the answers the
    /// last run saved for everything before it.
    pub fn rerun_from(&mut self, fi: usize, step_id: u64, only: bool) -> Result<(), String> {
        let Some(f) = self.flows.get(fi) else { return Err("That workflow is gone.".into()) };
        if f.running() {
            return Err("It's running. Stop it first.".into());
        }
        let Some(last) = f.last_run().cloned() else { return Err("Run it once first: there are no saved answers yet.".into()) };
        let Some(step) = f.step(step_id).cloned() else { return Err("That step is gone.".into()) };
        if !step.kind.runs() {
            return Err("Notes don't run.".into());
        }
        if let Some(r) = repeat_around(&f.steps, &f.links, step_id) {
            let rn = f.step(r).map(|s| s.name.clone()).unwrap_or_default();
            return Err(format!("This step runs inside \u{201c}{rn}\u{201d}, round by round. Run again from \u{201c}{rn}\u{201d} instead."));
        }
        let probs = self.flow_problems(fi);
        if !probs.is_empty() {
            return Err(probs.join(" "));
        }
        let f = &self.flows[fi];
        let scope = rerun_scope(&f.links, step_id, only);
        // what flows into the chosen step must have an answer saved
        if step.kind != StepKind::Start {
            for l in f.links.iter().filter(|l| l.to == step_id && !is_return(&f.steps, &f.links, l)) {
                let saved = last.step(l.from).is_some_and(|s| s.state == StepState::Done);
                let from_name = f.step(l.from).map(|s| s.name.clone()).unwrap_or_default();
                if !saved && last.step(l.from).is_some_and(|s| s.state != StepState::Skipped) {
                    return Err(format!("\u{201c}{from_name}\u{201d} has no saved answer from the last run. Run again from it instead."));
                }
            }
            if !f.links.iter().filter(|l| l.to == step_id).any(|l| last.step(l.from).is_some_and(|s| s.state == StepState::Done)) {
                return Err("Nothing before this step finished in the last run, so it has nothing to start from. Run again from an earlier step.".into());
            }
        }
        let changed = self.rerun_changes(fi, step_id);
        let version = self.save_flow_version(fi);
        self.seed_counter += 1;
        let run_id = self.seed_counter;
        let started = self.now_label();
        let f = &mut self.flows[fi];
        let mut steps = Vec::new();
        let mut reused = Vec::new();
        for s in f.steps.iter().filter(|s| s.kind.runs()) {
            let old = last.step(s.id);
            let sr = if scope.contains(&s.id) {
                StepRun::waiting(s.id)
            } else if only && reaches_from(&f.links, step_id, s.id) {
                StepRun { step_id: s.id, state: StepState::Skipped, ..Default::default() }
            } else {
                match old {
                    Some(o) if o.state == StepState::Done => {
                        reused.push(s.name.clone());
                        StepRun { reused: true, job: None, ..o.clone() }
                    }
                    _ => StepRun { step_id: s.id, state: StepState::Skipped, ..Default::default() },
                }
            };
            steps.push(sr);
        }
        let mut notes = Vec::new();
        let what = if only { format!("Tried only \u{201c}{}\u{201d}.", step.name) } else { format!("Ran again from \u{201c}{}\u{201d}.", step.name) };
        notes.push(what);
        if !reused.is_empty() {
            notes.push(format!("Reused from the run before: {}.", reused.join(", ")));
        }
        if !changed.is_empty() {
            notes.push(format!("Changed since that run, so their reused answers come from the old version: {}.", changed.join(", ")));
        }
        f.runs.push(FlowRun {
            id: run_id,
            started,
            state: RunState::Running,
            steps,
            plan: f.steps.clone(),
            links: f.links.clone(),
            // Start reads this: the input the last run began with
            result: if step.kind == StepKind::Start { last.step(step_id).map(|s| s.output.clone()).unwrap_or_default() } else { String::new() },
            version,
            notes,
        });
        if f.runs.len() > MAX_RUNS_KEPT {
            let extra = f.runs.len() - MAX_RUNS_KEPT;
            f.runs.drain(0..extra);
        }
        let name = f.name.clone();
        self.say(format!("Running \u{201c}{name}\u{201d} again from \u{201c}{}\u{201d}", step.name));
        self.tick_flows();
        Ok(())
    }
}

/// The steps a run from `step_id` runs: it, and (unless `only`) everything
/// after it.
fn rerun_scope(links: &[Link], step_id: u64, only: bool) -> HashSet<u64> {
    let mut scope = HashSet::from([step_id]);
    if !only {
        let mut todo = vec![step_id];
        while let Some(n) = todo.pop() {
            for l in links.iter().filter(|l| l.from == n) {
                if scope.insert(l.to) {
                    todo.push(l.to);
                }
            }
        }
    }
    scope
}

fn reaches_from(links: &[Link], from: u64, to: u64) -> bool {
    from != to && rerun_scope(links, from, false).contains(&to)
}

/// "For each": every item with what its round gave back.
fn each_results(rr: &RepeatRun) -> String {
    rr.items
        .iter()
        .zip(rr.results.iter())
        .enumerate()
        .map(|(k, (item, out))| format!("{}. {item}\n{out}", k + 1))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// "Until": what the next round starts from: the last answer, and what the
/// deciding agent said to change.
fn carry_on(rr: &RepeatRun) -> String {
    if rr.fix.trim().is_empty() {
        rr.last.clone()
    } else {
        format!("{}\n\nWhat to change: {}", rr.last, rr.fix.trim())
    }
}

// ------------------------------------------------------------ starters

impl Flow {
    /// Draft, then an agent decides whether it's good; if not, the draft
    /// goes round again with what to change. At most 4 rounds.
    pub fn draft_until_good(id: u64, name: &str, writer: Option<u64>, judge: Option<u64>) -> Flow {
        let start = Step::new(1, StepKind::Start, "Start", 0.0, 150.0);
        let mut rep = Step::new(2, StepKind::Repeat, "Until it's good", 175.0, 150.0);
        rep.mode = RepeatMode::Until;
        rep.op = CheckOp::Agent;
        rep.agent_id = judge;
        rep.value = "Is this clear, correct and ready to use as it is?".into();
        rep.rounds = 4;
        let mut draft = Step::new(3, StepKind::Agent, "Draft", 350.0, 40.0);
        draft.agent_id = writer;
        draft.text = "Write a short, clear piece for this. If an earlier draft and what to change are below, improve that draft instead of starting over.\n\n{{previous}}".into();
        let out = Step::new(4, StepKind::Output, "Show result", 350.0, 260.0);
        Flow {
            id,
            name: name.to_string(),
            steps: vec![start, rep, draft, out],
            links: vec![
                Link { from: 1, to: 2, branch: None },
                Link { from: 2, to: 3, branch: Some(true) },
                Link { from: 3, to: 2, branch: None },
                Link { from: 2, to: 4, branch: Some(false) },
            ],
            runs: Vec::new(),
            versions: Vec::new(),
        }
    }

    /// One agent task for each line of a list; the answers come together.
    pub fn each_item(id: u64, name: &str, agent: Option<u64>) -> Flow {
        let start = Step::new(1, StepKind::Start, "Start", 0.0, 150.0);
        let mut rep = Step::new(2, StepKind::Repeat, "Each item", 175.0, 150.0);
        rep.mode = RepeatMode::Each;
        rep.rounds = 10;
        let mut one = Step::new(3, StepKind::Agent, "Do one", 350.0, 40.0);
        one.agent_id = agent;
        one.text = "Do this one item, briefly: {{item}}".into();
        let out = Step::new(4, StepKind::Output, "Show all", 350.0, 260.0);
        Flow {
            id,
            name: name.to_string(),
            steps: vec![start, rep, one, out],
            links: vec![
                Link { from: 1, to: 2, branch: None },
                Link { from: 2, to: 3, branch: Some(true) },
                Link { from: 3, to: 2, branch: None },
                Link { from: 2, to: 4, branch: Some(false) },
            ],
            runs: Vec::new(),
            versions: Vec::new(),
        }
    }
}

impl App {
    fn real_agents(&self) -> Vec<u64> {
        self.agents.iter().filter(|a| a.provider.is_real() && !a.archived).map(|a| a.id).collect()
    }

    pub fn new_until_flow(&mut self) -> usize {
        let id = self.flows.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let real = self.real_agents();
        let writer = real.first().copied();
        let judge = real.get(1).copied().or(writer);
        self.flows.push(Flow::draft_until_good(id, "Draft until it's good", writer, judge));
        self.flow_sel = self.flows.len() - 1;
        self.flow_step_sel = 0;
        self.flows.len() - 1
    }

    pub fn new_each_flow(&mut self) -> usize {
        let id = self.flows.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let agent = self.real_agents().first().copied();
        self.flows.push(Flow::each_item(id, "Each item on a list", agent));
        self.flow_sel = self.flows.len() - 1;
        self.flow_step_sel = 0;
        self.flows.len() - 1
    }
}

// ------------------------------------------------------------ a taught skill as a step

/// A workflow whose one agent step uses a taught skill; the person adds it
/// to other workflows from there, or starts it as it is.
pub fn taught_flow(app: &mut App, agent: u64, skill: &str) -> Result<u64, String> {
    use crate::flow::{Link, Step, StepKind};
    let id = app.flows.iter().map(|f| f.id).max().unwrap_or(0) + 1;
    let start = Step::new(1, StepKind::Start, "Start", 0.0, 150.0);
    let mut one = Step::new(2, StepKind::Agent, skill, 175.0, 150.0);
    one.agent_id = Some(agent);
    one.text = format!("Use your Rookery skill \u{201c}{skill}\u{201d} for this: {{{{previous}}}}\n\n{}", crate::showme::ALWAYS_ASK);
    let out = Step::new(3, StepKind::Output, "Show result", 350.0, 150.0);
    app.flows.push(crate::flow::Flow {
        id,
        name: skill.chars().take(60).collect(),
        steps: vec![start, one, out],
        links: vec![Link { from: 1, to: 2, branch: None }, Link { from: 2, to: 3, branch: None }],
        runs: Vec::new(),
        versions: Vec::new(),
    });
    Ok(id)
}
