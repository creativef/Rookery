//! A plan in stages: the riskiest part first, and nothing of a later stage
//! before the one in front of it is proven.
//!
//! `Project.stage` is the furthest stage that has started. It only moves on
//! when every line up to it is proven or left out, or when the person says to
//! go on without them. A file changed later takes a tick off without closing
//! the stage again: that line is tested again before the next stage starts.
//! A line the person changed or added does hold back what hasn't started.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::project_run::Reply;
use crate::projects::*;

/// Lines in the first stage.
pub const FIRST_MAX: usize = 3;
/// Lines in each stage after it.
pub const STAGE_MAX: usize = 6;
/// How often a plan goes back to the chief before Rookery splits it itself.
pub const RESEND: u8 = 2;

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Stage {
    /// What is there once it's proven, in a few words.
    pub name: String,
    /// The person chose to go on although it isn't proven.
    #[serde(default)]
    pub without: bool,
}

fn most(stage: usize) -> usize {
    if stage <= 1 { FIRST_MAX } else { STAGE_MAX }
}

/// Several things in one line: a list of sentences, or a very long list.
pub fn holds_many(text: &str) -> bool {
    let whole = |s: &&str| s.split_whitespace().count() >= 3;
    let parts = text.split(['\n', ';']).flat_map(|p| p.split(". ")).filter(whole).count();
    parts >= 4 || text.matches(',').count() >= 12
}

impl Project {
    /// There's more than one stage to show.
    pub fn staged(&self) -> bool {
        self.stages.len() > 1
    }
    fn without(&self, stage: u32) -> bool {
        self.stages.get((stage as usize).wrapping_sub(1)).is_some_and(|s| s.without)
    }
    pub fn stage_lines(&self, stage: u32) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |i| i.stage == stage)
    }
    /// What a stage is for, in the chief's words or its first line's.
    pub fn stage_name(&self, stage: u32) -> String {
        match self.stages.get((stage as usize).wrapping_sub(1)).map(|s| s.name.trim()) {
            Some(n) if !n.is_empty() => n.trim_end_matches('.').to_string(),
            _ => self.stage_lines(stage).next().map(|i| crate::truncate(i.text.trim_end_matches('.'), 80)).unwrap_or_default(),
        }
    }

    /// Whether a line that hasn't started may start, as far as stages go.
    pub fn stage_open(&self, i: &Item) -> bool {
        if self.stages.is_empty() || i.stage <= 1 {
            return true;
        }
        // proven once, and only waiting for a new test
        let was = |x: &Item| x.st == St::Recheck || (x.judge && x.st == St::Built && x.proof.is_some());
        i.stage <= self.stage && self.items.iter().filter(|x| !x.full && x.stage < i.stage && !self.without(x.stage)).all(|x| matches!(x.st, St::Proven | St::LeftOut) || was(x))
    }

    /// Every line up to the running stage is settled.
    pub fn stage_done(&self) -> bool {
        self.items.iter().filter(|x| !x.full && x.stage <= self.stage && !self.without(x.stage)).all(|x| matches!(x.st, St::Proven | St::LeftOut))
    }
    /// The running stage is settled only because all of it was left out.
    pub fn stage_empty(&self) -> bool {
        !self.without(self.stage) && !self.stage_lines(self.stage).any(|x| x.st == St::Proven)
    }
    /// The running stage isn't proven, and there's one after it.
    pub fn stage_holds(&self) -> bool {
        self.stage >= 1 && (self.stage as usize) < self.stages.len() && !self.stage_done()
    }

    /// This line can't start because a line in `hit` isn't proven.
    pub(crate) fn waits_for_stage_of(&self, i: &Item, hit: &[u32]) -> bool {
        i.st == St::Todo && i.stage > 1 && self.items.iter().any(|x| hit.contains(&x.n) && !x.full && x.stage < i.stage && !self.without(x.stage) && !matches!(x.st, St::Proven | St::LeftOut))
    }
    /// A line of an earlier stage waits for the person, so this one does too.
    pub(crate) fn stage_waits_on_person(&self, i: &Item) -> bool {
        if self.stages.is_empty() || i.st != St::Todo || i.full || self.stage_open(i) {
            return false;
        }
        self.open_asks().any(|a| matches!(a.kind, AskKind::Stage(_))) || self.items.iter().filter(|x| !x.full && x.stage < i.stage && !matches!(x.st, St::Proven | St::LeftOut)).any(|x| self.asked_about(x.n) || self.waits_on_person(x.n, 0))
    }

    /// Lines were taken off the plan by hand: no stage is left empty.
    pub fn tidy_stages(&mut self) {
        if self.stages.is_empty() {
            return;
        }
        let keep: Vec<u32> = (1..=self.stages.len() as u32).filter(|s| self.items.iter().any(|i| !i.full && i.stage == *s)).collect();
        let keep = if keep.is_empty() { vec![1] } else { keep };
        self.stages = keep.iter().map(|s| self.stages[*s as usize - 1].clone()).collect();
        let last = self.stages.len() as u32;
        for i in &mut self.items {
            i.stage = if i.full { last } else { keep.iter().position(|s| *s == i.stage).map(|k| k as u32 + 1).unwrap_or(last) };
        }
    }

    /// "Stage 2 of 4: The basket works"
    pub fn stage_words(&self) -> String {
        format!("Stage {} of {}: {}", self.stage.max(1), self.stages.len(), self.stage_name(self.stage.max(1)))
    }
    /// For whoever builds: what to leave alone for now.
    pub(crate) fn stage_part(&self) -> String {
        if !self.staged() {
            return String::new();
        }
        format!("\nThe work goes in stages, and this is {}. Don't build ahead for later stages: they start when this one is proven, and may still change.\n", self.stage_words())
    }
}

/// The stages an answer gives its lines. Lines never go back to an earlier
/// stage than the line before them, so nothing starts before what it follows.
pub fn stages_of(v: &Value, items: &mut [Item]) -> Vec<Stage> {
    let said = v["items"].as_array().cloned().unwrap_or_default();
    let names = v["stages"].as_array().cloned().unwrap_or_default();
    let (mut raw, mut out) = (0, Vec::<Stage>::new());
    for i in items.iter_mut() {
        let s = said.get(i.n as usize - 1).and_then(|x| x["stage"].as_u64()).unwrap_or(raw).clamp(1, ITEMS_MAX as u64).max(raw);
        if s != raw || out.is_empty() {
            let name = names.get(s as usize - 1).map(|n| n.as_str().map(|t| crate::clip(t.trim(), 160)).unwrap_or_else(|| text_of(n, "proves", 160))).unwrap_or_default();
            out.push(Stage { name, without: false });
            raw = s;
        }
        i.stage = out.len() as u32;
    }
    out
}

/// What the chief has to change before the person sees the plan.
pub fn faults(items: &[Item], stages: &[Stage]) -> Vec<String> {
    let mut v = Vec::new();
    for s in 1..=stages.len() {
        let n = items.iter().filter(|i| !i.full && i.stage as usize == s).count();
        if n > most(s) {
            v.push(if s == 1 { format!("Stage 1 has {n} items. It may have {FIRST_MAX} at most: only what proves the hardest, riskiest part on real content. Put the rest in later stages.") } else { format!("Stage {s} has {n} items. A stage has {STAGE_MAX} at most, so split it.") });
        }
    }
    for i in items.iter().filter(|i| holds_many(&i.text)) {
        v.push(format!("Item {} holds many things at once. Split it into items that are each proven on their own: {}", i.n, crate::truncate(&i.text, 160)));
    }
    v
}

/// The chief didn't split it: Rookery does, in the order the lines have.
pub fn split(items: &mut [Item], stages: &mut Vec<Stage>) {
    let old = std::mem::take(stages);
    let (mut was, mut n) = (0, 0);
    for i in items.iter_mut() {
        if i.full {
            i.stage = stages.len().max(1) as u32;
            continue;
        }
        if i.stage != was || n >= most(stages.len()) {
            // the second half of a stage goes by its own first line
            stages.push(Stage { name: if i.stage != was { old.get(i.stage as usize - 1).map(|s| s.name.clone()).unwrap_or_default() } else { String::new() }, without: false });
            was = i.stage;
            n = 0;
        }
        n += 1;
        i.stage = stages.len() as u32;
    }
}

/// Which stage each new line of a change goes in. What the chief doesn't say
/// goes last, never early, and a stage that's full makes a new one.
pub fn place(p: &Project, c: &mut Change, said: &[Option<u32>], names: &[String]) {
    if p.stages.is_empty() {
        return;
    }
    let there = p.stages.len();
    let mut load: Vec<usize> = (1..=there as u32).map(|s| p.stage_lines(s).filter(|i| !i.full && !matches!(i.st, St::Proven | St::LeftOut) && !c.remove.contains(&i.n)).count()).collect();
    for (k, i) in c.add.iter_mut().enumerate() {
        let least = i.after.iter().filter_map(|a| p.item(*a)).map(|x| x.stage as usize).max().unwrap_or(1).max(1);
        let mut s = said.get(k).copied().flatten().map(|s| s as usize).unwrap_or(there).clamp(1, load.len() + 1).max(least);
        while load.get(s - 1).is_some_and(|n| *n >= most(s)) {
            s += 1;
        }
        while load.len() < s {
            c.stages.push(Stage { name: names.get(c.stages.len()).cloned().unwrap_or_default(), without: false });
            load.push(0);
        }
        load[s - 1] += 1;
        i.stage = s as u32;
    }
}

impl crate::model::App {
    /// Start the next stage when this one is proven. Asks once when nothing
    /// in it was.
    pub(crate) fn open_stage(&mut self, i: usize) {
        let p = &mut self.projects.list[i];
        if p.stages.is_empty() {
            return;
        }
        p.stage = p.stage.max(1);
        let now = p.stage;
        let asked = p.open_asks().any(|a| matches!(a.kind, AskKind::Stage(_)));
        if now as usize >= p.stages.len() || !p.stage_done() || !p.stage_empty() {
            // answered some other way: a line was added, or proven
            for a in p.asks.iter_mut().filter(|a| a.answer.is_none() && matches!(a.kind, AskKind::Stage(_))) {
                a.answer = Some("No longer needed".into());
            }
        }
        if now as usize >= p.stages.len() || !p.stage_done() {
            return;
        }
        if p.stage_empty() {
            if !asked {
                let (name, next) = (p.stage_name(now), p.stage_name(now + 1));
                self.new_ask(i, Ask { id: 0, kind: AskKind::Stage(now), title: format!("Start stage {} with nothing proven?", now + 1), why: format!("Every line of stage {now} was left out, so nothing shows that this works yet: {name}. Stage {} would be built on it: {next}.", now + 1), steps: Vec::new(), minutes: 0, items: Vec::new(), hold: false, at: 0, agent: 0, answer: None, beside: false, wish: Wish::Do });
            }
            return;
        }
        // one last look at the files before anything is built on them
        self.recheck(i, None);
        let p = &mut self.projects.list[i];
        if !p.stage_done() {
            return;
        }
        p.stage = now + 1;
        let how = if p.without(now) { format!("Going on without stage {now}") } else { format!("Stage {now} is proven: {}", p.stage_name(now)) };
        let next = p.stage_name(now + 1);
        p.log(if next.is_empty() { format!("{how}. Stage {} starts now.", now + 1) } else { format!("{how}. Stage {} starts now: {next}.", now + 1) });
        self.papers(i);
    }

    /// The person starts the next stage although this one isn't proven. Its
    /// open lines stay on the list.
    pub fn go_on_without_stage(&mut self, id: u64) {
        let Some(p) = self.projects.get_mut(id) else { return };
        let now = p.stage;
        if (now as usize) >= p.stages.len() || now == 0 {
            return;
        }
        p.stages[now as usize - 1].without = true;
        let ask = p.open_asks().find(|a| matches!(a.kind, AskKind::Stage(_))).map(|a| a.id);
        p.history.push((crate::mail::now_secs(), format!("starting stage {} before stage {now} was proven", now + 1)));
        p.decided.push(format!("They chose to start stage {} although stage {now} isn't proven.", now + 1));
        if let Some(a) = ask {
            let _ = self.answer_ask(id, a, Reply::Yes, "");
        }
    }
}
