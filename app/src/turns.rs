//! Agents take turns on what they share. A job touches its agent's folder,
//! and any folder or file its words name that exists on this Mac. Two
//! agents whose jobs touch the same place (one inside the other counts) don't
//! run at once: the later one waits, in the order they began waiting, and
//! Work says for whom and for what.
//!
//! No deadlocks: a job takes everything it touches at once, when it starts,
//! and holds nothing while it waits; waiters go strictly by when they began
//! waiting. A run that holds a place longer than `HOLD_MAX` lets the others
//! go ahead anyway.
//!
//! The browser needs no turn here: each agent has its own profile, and a
//! room's "only X drives the browser" already routes others' web work to X.

use std::path::{Path, PathBuf};

use crate::model::{App, QueueState};

/// How long one run may keep others waiting for a place (seconds).
pub const HOLD_MAX: i64 = 20 * 60;
/// Paths named in a job's words that are looked at, at most.
const NAMED_MAX: usize = 8;

/// The places a job touches: the agent's folder, and existing folders or
/// files its words name (under the home folder, /Volumes or a temporary
/// folder; never the home folder itself).
pub fn places(workspace: &str, words: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        let p = p.canonicalize().unwrap_or(p);
        // a place inside one already listed adds nothing
        if !v.iter().any(|x| p.starts_with(x)) {
            v.push(p);
        }
    };
    if !workspace.trim().is_empty() {
        add(crate::engines::expand_home(workspace));
    }
    let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_default();
    let mut named = 0;
    for raw in words.split(|c: char| c.is_whitespace() || matches!(c, '`' | '"' | '\'' | '(' | ')' | '<' | '>' | '[' | ']' | ',')) {
        if named >= NAMED_MAX {
            break;
        }
        let t = raw.trim_end_matches(['.', ':', ';', '!', '?']);
        if !(t.starts_with("~/") || t.starts_with('/')) || t.len() < 4 {
            continue;
        }
        let p = crate::engines::expand_home(t);
        let tmp = std::env::temp_dir();
        let inside = (!home.as_os_str().is_empty() && p.starts_with(&home)) || p.starts_with("/Volumes/") || p.starts_with("/private/tmp/") || p.starts_with("/tmp/") || (p.starts_with(&tmp) && p != tmp);
        if !inside || crate::engines::too_broad(&p) || !p.exists() {
            continue;
        }
        named += 1;
        add(p);
    }
    v
}

/// Whether two sets of places meet: the same place, or one inside the other.
pub fn meet<'a>(a: &'a [PathBuf], b: &[PathBuf]) -> Option<&'a PathBuf> {
    a.iter().find(|x| b.iter().any(|y| x.starts_with(y) || y.starts_with(x)))
}

/// "~/work/shop" for a place under the home folder.
pub fn show(p: &Path) -> String {
    let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_default();
    let home = home.canonicalize().unwrap_or(home);
    match p.strip_prefix(&home) {
        Ok(rest) if !home.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => p.display().to_string(),
    }
}

impl App {
    fn job_places(&mut self, agent: usize, qid: u64) -> Vec<PathBuf> {
        if let Some(v) = self.job_places.get(&qid) {
            return v.clone();
        }
        if let Some(p) = self.projects.run_for(qid) {
            // planning and talking only read, so they never wait for a turn
            let mut v = if p.reads_only { Vec::new() } else { places(&p.folder.to_string_lossy(), "") };
            v.extend(p.dirs.iter().filter(|_| !p.reads_only).map(|d| d.canonicalize().unwrap_or_else(|_| d.clone())));
            self.job_places.insert(qid, v.clone());
            return v;
        }
        let a = &self.agents[agent];
        let words = a.prompts.get(&qid).cloned().or_else(|| a.queue.iter().find(|q| q.id == qid).map(|q| q.text.clone())).unwrap_or_default();
        let v = places(&a.workspace, &words);
        self.job_places.insert(qid, v.clone());
        v
    }

    /// Why agent `i`'s next job must wait for its turn, or None when it may
    /// start. Marks the job as waiting (with when it began) as a side effect.
    pub fn turn_wait(&mut self, i: usize) -> Option<String> {
        let a = &self.agents[i];
        if self.runs.contains_key(&a.id) {
            return None;
        }
        // the job about to start: one marked running with no run yet (a
        // job handed to an idle agent is), else the first waiting
        let Some(qid) = a.queue.iter().find(|q| q.state == QueueState::Running).or_else(|| a.queue.iter().find(|q| q.state == QueueState::Waiting)).map(|q| q.id) else { return None };
        let me = a.id;
        let mine = self.job_places(i, qid);
        if mine.is_empty() {
            return None;
        }
        let now = crate::mail::now_secs();
        let my_since = self.agents[i].queue.iter().find(|q| q.id == qid).map(|q| q.wait_since).unwrap_or(0);
        let mut why: Option<String> = None;
        for j in 0..self.agents.len() {
            if j == i || !self.agents[j].provider.is_real() {
                continue;
            }
            let other = &self.agents[j];
            let name = other.name.clone();
            // someone running there now
            if let Some(q) = other.queue.iter().find(|q| q.state == QueueState::Running).map(|q| (q.id, q.started)) {
                if !self.runs.contains_key(&other.id) {
                    continue;
                }
                if q.1 > 0 && now - q.1 > HOLD_MAX {
                    continue;
                }
                let theirs = self.job_places(j, q.0);
                if let Some(p) = meet(&mine, &theirs) {
                    why = Some(format!("waiting for {name} to finish with {}", show(p)));
                    break;
                }
                continue;
            }
            // someone who began waiting for the same place first
            let other = &self.agents[j];
            if other.queue_paused || other.session != crate::model::SessionState::Working {
                continue;
            }
            let Some((oq, since)) = other.queue.iter().find(|q| q.state == QueueState::Waiting).map(|q| (q.id, q.wait_since)) else { continue };
            let first = since > 0 && (my_since == 0 || since < my_since || (since == my_since && self.agents[j].id < me));
            if !first {
                continue;
            }
            let theirs = self.job_places(j, oq);
            if let Some(p) = meet(&mine, &theirs) {
                why = Some(format!("waiting its turn after {name} for {}", show(p)));
                break;
            }
        }
        let a = &mut self.agents[i];
        if let Some(q) = a.queue.iter_mut().find(|q| q.id == qid) {
            match &why {
                Some(w) => {
                    // not started: it waits in line like any other
                    if q.state == QueueState::Running {
                        q.state = QueueState::Waiting;
                    }
                    if q.wait_since == 0 {
                        q.wait_since = now.max(1);
                    }
                    q.wait = Some(w.clone());
                }
                None => {
                    q.wait = None;
                    q.wait_since = 0;
                }
            }
        }
        why
    }

    /// Forget what finished jobs touched.
    pub fn forget_places(&mut self) {
        if self.job_places.len() < 64 {
            return;
        }
        let live: std::collections::HashSet<u64> = self.agents.iter().flat_map(|a| a.queue.iter().filter(|q| q.state != QueueState::Done).map(|q| q.id)).collect();
        self.job_places.retain(|q, _| live.contains(q));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use crate::providers::Provider;

    fn two_on(dir: &Path) -> App {
        let mut app = App::demo();
        app.show_placeholders = false;
        for i in 0..3 {
            let a = &mut app.agents[i];
            a.provider = Provider::Claude;
            a.queue.clear();
            a.session = SessionState::Working;
            a.workspace = dir.join(format!("own{i}")).to_string_lossy().to_string();
            std::fs::create_dir_all(dir.join(format!("own{i}"))).unwrap();
        }
        app
    }

    fn job(app: &mut App, i: usize, qid: u64, text: &str, state: QueueState) {
        app.agents[i].queue.push(QueueItem { id: qid, text: text.into(), state, started: if state == QueueState::Running { crate::mail::now_secs() } else { 0 }, ..Default::default() });
        if state == QueueState::Running {
            let id = app.agents[i].id;
            app.runs.insert(id, (crate::engines::Run::scripted(vec![]), qid));
        }
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rookery-turns-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("shop/assets")).unwrap();
        d
    }

    #[test]
    fn a_job_touches_its_folder_and_the_places_its_words_name() {
        let d = scratch("places");
        let p = places(&d.join("shop").to_string_lossy(), &format!("Update {}/shop/assets, and see /nowhere/at/all.", d.display()));
        let shop = d.join("shop").canonicalize().unwrap();
        assert_eq!(p.first(), Some(&shop));
        assert_eq!(p.len(), 1, "a path inside the folder is the same place; a missing one is no place: {p:?}");
        assert!(meet(&[shop.join("assets")], &[shop.clone()]).is_some(), "inside counts");
        assert!(meet(&[d.join("a")], &[d.join("ab")]).is_none(), "a name that merely starts alike doesn't");
    }

    #[test]
    fn two_agents_on_one_shared_folder_take_turns_in_the_order_they_began_waiting() {
        let d = scratch("order");
        let shared = d.join("shop");
        let mut app = two_on(&d);
        let line = format!("Update the price list in {}", shared.display());
        job(&mut app, 0, 1, &line, QueueState::Running);
        job(&mut app, 1, 2, &line, QueueState::Waiting);
        let name0 = app.agents[0].name.clone();
        let w = app.turn_wait(1).expect("Marrow waits");
        assert!(w.contains(&name0) && w.contains("shop"), "{w}");
        assert_eq!(app.agents[1].queue[0].wait.as_deref(), Some(w.as_str()), "Work can show why");
        // a third one comes along later: it queues behind the second
        std::thread::sleep(std::time::Duration::from_millis(1100));
        job(&mut app, 2, 3, &line, QueueState::Waiting);
        assert!(app.turn_wait(2).is_some());
        // the first finishes: the second goes, the third still waits its turn
        app.runs.clear();
        app.agents[0].queue[0].state = QueueState::Done;
        assert!(app.turn_wait(2).unwrap().contains(&app.agents[1].name), "behind the one that waited first");
        assert_eq!(app.turn_wait(1), None);
        assert!(app.agents[1].queue[0].wait.is_none());
        // a job elsewhere never waits
        job(&mut app, 0, 4, "Tidy your own notes", QueueState::Waiting);
        assert_eq!(app.turn_wait(0), None);
    }

    #[test]
    fn a_run_that_holds_a_place_too_long_lets_the_others_go() {
        let d = scratch("timeout");
        let mut app = two_on(&d);
        let line = format!("Work in {}", d.join("shop").display());
        job(&mut app, 0, 1, &line, QueueState::Running);
        job(&mut app, 1, 2, &line, QueueState::Waiting);
        assert!(app.turn_wait(1).is_some());
        app.agents[0].queue[0].started -= HOLD_MAX + 1;
        assert_eq!(app.turn_wait(1), None);
    }

    #[test]
    fn the_engine_loop_holds_a_waiting_job_back() {
        let d = scratch("loop");
        let mut app = two_on(&d);
        let line = format!("Work in {}", d.join("shop").display());
        job(&mut app, 0, 1, &line, QueueState::Running);
        job(&mut app, 1, 2, &line, QueueState::Waiting);
        app.start_next_run(1);
        assert_eq!(app.agents[1].queue[0].state, QueueState::Waiting, "not started while the other has the folder");
        assert!(app.agents[1].queue[0].wait.is_some());
    }
}
