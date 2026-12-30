//! What each agent is really doing right now, from its engine's own events,
//! so the house can show it: reading, writing, running a command, on the web,
//! thinking, waiting on another agent, or talking. A pose is held for at
//! least `HOLD` seconds so the room never flickers between them.

use std::collections::HashMap;

/// What the room shows the bird doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Doing {
    /// Working, with no event that says more (an unknown tool).
    #[default]
    Work,
    /// Reading files, searching them, or opening a skill: a book or paper.
    Read,
    /// Writing or editing a file: at the desk, the page filling.
    Write,
    /// Running a command: tools and small sparks.
    Run,
    /// Fetching a page, searching the web, using its browser: a globe.
    Web,
    /// Nothing heard for a while: looking up, slow steps.
    Think,
    /// Asked another agent and waiting for its answer: watching the door.
    Wait,
    /// The answer is coming in: talking.
    Speak,
}

impl Doing {
    /// The words for it, as the hover line and VoiceOver say them.
    pub fn words(self) -> &'static str {
        match self {
            Doing::Work => "working",
            Doing::Read => "reading",
            Doing::Write => "writing",
            Doing::Run => "running a command",
            Doing::Web => "on the web",
            Doing::Think => "thinking",
            Doing::Wait => "waiting on another agent",
            Doing::Speak => "answering",
        }
    }
}

/// The least time a pose is shown before the next one may replace it.
pub const HOLD: f64 = 2.0;
/// With no event for this long, a working agent is shown thinking.
pub const QUIET: f64 = 8.0;

/// What one engine tool name means for the room. Claude Code and Codex
/// names, Rookery's own tools, and anything else as plain work.
pub fn of_tool(name: &str) -> Doing {
    let n = name.to_ascii_lowercase();
    // another agent: asked, and the run waits on the answer
    if n.contains("message_agent") || n.contains("ask_agent") || n.contains("wait_for") {
        return Doing::Wait;
    }
    if n.contains("browser") || n.starts_with("web") || n.contains("fetch") || n.contains("search_web") {
        return Doing::Web;
    }
    match n.as_str() {
        "read" | "grep" | "glob" | "ls" | "notebookread" | "used skill" | "view_image" => Doing::Read,
        "write" | "edit" | "multiedit" | "notebookedit" | "edited" | "apply_patch" => Doing::Write,
        "bash" | "ran" | "bashoutput" | "killshell" | "shell" | "exec_command" | "local_shell" => Doing::Run,
        "task" | "agent" | "todowrite" | "update_plan" | "exitplanmode" => Doing::Think,
        _ => Doing::Work,
    }
}

/// One agent's activity: what it did last, and what the room shows.
#[derive(Clone, Copy, Debug, Default)]
pub struct Activity {
    pub latest: Doing,
    pub latest_at: f64,
    pub shown: Doing,
    pub shown_since: f64,
}

impl Activity {
    /// The engine said something: remember it (it shows once the pose
    /// before it has had its time).
    pub fn note(&mut self, d: Doing, now: f64) {
        if self.latest_at == 0.0 && self.shown_since == 0.0 {
            self.shown = d;
            self.shown_since = now;
        }
        self.latest = d;
        self.latest_at = now;
    }

    /// What to draw now. A quiet run turns to thinking; a change waits
    /// until the shown pose has been up for `HOLD` seconds.
    pub fn shown(&mut self, now: f64) -> Doing {
        let want = if self.latest_at > 0.0 && now - self.latest_at > QUIET && self.latest != Doing::Wait { Doing::Think } else { self.latest };
        if want != self.shown && now - self.shown_since >= HOLD {
            self.shown = want;
            self.shown_since = now;
        }
        self.shown
    }
}

/// What finished, for the room's short moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// The page goes into the tray and the bird fluffs up.
    Done,
    /// A quiet slump and a crumpled page.
    Failed,
}

/// How long a done or failed moment lasts, in seconds.
pub const MOMENT: f64 = 1.5;

/// Every agent's activity and moments, by agent id. Not saved.
#[derive(Default)]
pub struct Board {
    pub by_agent: HashMap<u64, Activity>,
    pub moments: HashMap<u64, (Moment, f64)>,
    /// Pictures only: hold every moment at this point, so it can be seen.
    pub pinned: Option<f32>,
}

impl Board {
    pub fn note(&mut self, agent: u64, d: Doing, now: f64) {
        self.by_agent.entry(agent).or_default().note(d, now);
    }

    /// A run started or ended: the next one starts fresh.
    pub fn clear(&mut self, agent: u64) {
        self.by_agent.remove(&agent);
    }

    pub fn shown(&mut self, agent: u64, now: f64) -> Option<Doing> {
        self.by_agent.get_mut(&agent).map(|a| a.shown(now))
    }

    /// Once a frame: every pose moves on if its time is up.
    pub fn tick(&mut self, now: f64) {
        for a in self.by_agent.values_mut() {
            a.shown(now);
        }
    }

    /// How long the room has shown what it shows now, in seconds.
    pub fn held_for(&self, agent: u64, now: f64) -> Option<f64> {
        self.by_agent.get(&agent).map(|a| (now - a.shown_since).max(0.0))
    }

    /// What the room shows for this agent, as of the last tick.
    pub fn current(&self, agent: u64) -> Option<Doing> {
        self.by_agent.get(&agent).map(|a| a.shown)
    }

    pub fn finished(&mut self, agent: u64, m: Moment, now: f64) {
        self.moments.insert(agent, (m, now));
    }

    /// The moment going on now, with how far through it is (0 to 1).
    pub fn moment(&self, agent: u64, now: f64) -> Option<(Moment, f32)> {
        let (m, at) = *self.moments.get(&agent)?;
        if let Some(p) = self.pinned {
            return Some((m, p));
        }
        let p = (now - at) / MOMENT;
        (0.0..1.0).contains(&p).then_some((m, p as f32))
    }
}

/// Seconds on one clock for the whole app (the scene's time is per frame).
pub fn now() -> f64 {
    use std::sync::OnceLock;
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() + 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_tools_map_to_what_the_room_shows() {
        // Claude Code's names
        assert_eq!(of_tool("Read"), Doing::Read);
        assert_eq!(of_tool("Grep"), Doing::Read);
        assert_eq!(of_tool("Edit"), Doing::Write);
        assert_eq!(of_tool("Write"), Doing::Write);
        assert_eq!(of_tool("Bash"), Doing::Run);
        assert_eq!(of_tool("WebFetch"), Doing::Web);
        assert_eq!(of_tool("WebSearch"), Doing::Web);
        assert_eq!(of_tool("TodoWrite"), Doing::Think);
        // Codex's
        assert_eq!(of_tool("Ran"), Doing::Run);
        assert_eq!(of_tool("Edited"), Doing::Write);
        // Rookery's own
        assert_eq!(of_tool("mcp__rookery__message_agent"), Doing::Wait);
        assert_eq!(of_tool("mcp__rookery__browser_open"), Doing::Web);
        assert_eq!(of_tool(crate::engines::USED_SKILL), Doing::Read);
        // anything else is plain work
        assert_eq!(of_tool("mcp__sheets__append_row"), Doing::Work);
        assert_eq!(of_tool(""), Doing::Work);
    }

    #[test]
    fn a_pose_is_held_at_least_two_seconds_so_it_never_flickers() {
        let mut a = Activity::default();
        a.note(Doing::Read, 10.0);
        assert_eq!(a.shown(10.0), Doing::Read);
        // a quick run of tools: the room keeps reading until its time is up
        a.note(Doing::Run, 10.3);
        a.note(Doing::Write, 10.6);
        assert_eq!(a.shown(10.7), Doing::Read);
        assert_eq!(a.shown(11.9), Doing::Read);
        // then the latest shows, and is itself held
        assert_eq!(a.shown(12.0), Doing::Write);
        a.note(Doing::Speak, 12.1);
        assert_eq!(a.shown(13.5), Doing::Write);
        assert_eq!(a.shown(14.0), Doing::Speak);
        // every change is at least HOLD apart
        let mut b = Activity::default();
        let mut last = (Doing::Work, 0.0);
        let mut t = 1.0;
        for k in 0..200 {
            b.note([Doing::Read, Doing::Run, Doing::Write, Doing::Web][k % 4], t);
            let s = b.shown(t);
            if s != last.0 {
                assert!(last.1 == 0.0 || t - last.1 >= HOLD - 1e-9, "changed after {:.2}s", t - last.1);
                last = (s, t);
            }
            t += 0.25;
        }
    }

    #[test]
    fn a_quiet_run_is_shown_thinking_and_waiting_stays_at_the_door() {
        let mut a = Activity::default();
        a.note(Doing::Run, 1.0);
        assert_eq!(a.shown(5.0), Doing::Run);
        assert_eq!(a.shown(1.0 + QUIET + 0.1), Doing::Think);
        let mut w = Activity::default();
        w.note(Doing::Wait, 1.0);
        assert_eq!(w.shown(60.0), Doing::Wait);
    }

    #[test]
    fn a_moment_lasts_its_time_and_then_is_gone() {
        let mut b = Board::default();
        b.finished(7, Moment::Done, 100.0);
        assert_eq!(b.moment(7, 100.0).map(|m| m.0), Some(Moment::Done));
        assert!(b.moment(7, 100.75).is_some_and(|m| (m.1 - 0.5).abs() < 1e-3));
        assert!(b.moment(7, 100.0 + MOMENT).is_none());
        assert!(b.moment(8, 100.0).is_none());
    }
}
