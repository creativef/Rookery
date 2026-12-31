// Rookery — real engines.
//
// An engine is a command-line agent already installed and signed in on this
// Mac (Claude Code today, Codex next). Rookery starts it as a child process in
// the agent's folder, reads its JSON lines on a background thread, and hands
// the UI a stream of plain events. Nothing here draws, and nothing here ever
// reads or stores a sign-in token: each CLI keeps its own login.

pub mod auth;
pub mod browser;
pub mod claude;
pub mod codex;
pub mod commands_off;
pub mod keys;

use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// One thing that happened during a run, in the order it happened.
#[derive(Clone, Debug, PartialEq)]
pub enum EngineEvent {
    /// The engine's own id for this conversation, used to resume it later.
    Session(String),
    /// More reply text to add to the current answer.
    Text(String),
    /// The agent used a tool (ran a command, read or edited a file).
    Tool { name: String, detail: String },
    /// What a tool gave back: whether it failed, and the start of its
    /// output (for noticing a job that goes in circles; never shown whole).
    ToolResult { failed: bool, text: String },
    /// For a project's own record of what was run: the call, with its id.
    /// Only sent when the run was started for a project.
    Did { id: String, what: String, detail: String },
    /// What that call gave back.
    Got { id: String, failed: bool, text: String },
    /// The engine refused an action because nobody could approve it.
    Denied(String),
    /// The engine stopped short of an action that needs the person's yes.
    /// `grant` is what to allow on the next run if they say yes (empty when
    /// the action can't be safely allowed one-off).
    NeedsApproval {
        action: String,
        detail: String,
        grant: String,
    },
    /// How full the conversation's context is now, in tokens.
    Usage(u32),
    /// What one whole run used, for the Usage page.
    Spend(Spend),
    /// The run met a usage limit that resets then (unix seconds).
    LimitResets(i64),
    /// The run finished normally.
    Done,
    /// The run failed; the text is a plain sentence for the person.
    Error(String),
}

/// How much of a tool's output a project keeps while its run goes on.
pub const PROOF_OUT: usize = 12_000;

/// The start and the end of a long output: results tend to be at the end.
pub fn both_ends(t: &str, n: usize) -> String {
    let len = t.chars().count();
    if len <= n {
        return t.to_string();
    }
    let half = n / 2;
    let head: String = t.chars().take(half).collect();
    let tail: String = t.chars().skip(len - half).collect();
    format!("{head}\n\u{2026}\n{tail}")
}

/// What a call was asked to do, for a project's record: the whole command,
/// or the file, address or words it was given.
pub fn call_detail(input: &serde_json::Value) -> String {
    use serde_json::Value;
    for k in ["command", "file_path", "path", "notebook_path", "url", "query"] {
        if let Some(t) = input.get(k).and_then(Value::as_str) {
            return t.chars().take(1500).collect();
        }
    }
    match input {
        Value::Null => String::new(),
        v => v.to_string().chars().take(600).collect(),
    }
}

/// Turns the engine's output, one line at a time, into events. Kept separate
/// from the process so it can be tested on recorded samples.
pub trait LineParser: Send {
    fn parse(&mut self, line: &str) -> Vec<EngineEvent>;
    /// Called once when the process has exited, with its exit code.
    fn finish(&mut self, code: Option<i32>) -> Vec<EngineEvent>;
}

/// Everything needed to start one run.
pub struct RunSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    /// The person's message, written to the engine's stdin and then closed.
    /// Passing it this way means it can never be mistaken for a flag.
    pub stdin: Option<String>,
    pub timeout: Duration,
    /// What the person calls this engine, for error messages ("Claude Code").
    pub display: String,
    /// The command that installs it, shown when it is missing.
    pub install_hint: String,
    /// Extra environment for the engine (a provider's address and key).
    pub env: Vec<(String, String)>,
}

/// A run in progress. Dropping it does not stop the process; call `stop`.
pub struct Run {
    rx: Receiver<EngineEvent>,
    child: Arc<Mutex<Option<Child>>>,
    finished: bool,
}

impl Run {
    /// A run that never started, and says why.
    pub fn refused(why: String) -> Run {
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(EngineEvent::Error(why));
        Run { rx, child: Arc::new(Mutex::new(None)), finished: false }
    }
    /// A run that replays fixed events (tests only): no process.
    #[cfg(test)]
    pub fn scripted(events: Vec<EngineEvent>) -> Run {
        let (tx, rx) = mpsc::channel::<EngineEvent>();
        for e in events {
            let _ = tx.send(e);
        }
        Run { rx, child: Arc::new(Mutex::new(None)), finished: false }
    }

    /// A scripted run that is still going after its events (tests only):
    /// the engine is alive, just not saying anything new.
    #[cfg(test)]
    pub fn scripted_open(events: Vec<EngineEvent>) -> Run {
        let (tx, rx) = mpsc::channel::<EngineEvent>();
        for e in events {
            let _ = tx.send(e);
        }
        std::mem::forget(tx);
        Run { rx, child: Arc::new(Mutex::new(None)), finished: false }
    }

    /// Every event that has arrived since the last call. Never blocks.
    pub fn drain(&mut self) -> Vec<EngineEvent> {
        let mut out = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(ev) => {
                    if matches!(ev, EngineEvent::Done | EngineEvent::Error(_)) {
                        self.finished = true;
                    }
                    out.push(ev);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if !self.finished {
                        self.finished = true;
                        out.push(EngineEvent::Error(
                            "The engine stopped without saying why.".into(),
                        ));
                    }
                    break;
                }
            }
        }
        out
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Kill the process. Safe to call more than once.
    pub fn stop(&mut self) {
        kill(&self.child);
        self.finished = true;
    }
}

/// Stop the engine and everything it started (shell commands, servers).
/// The engine runs in its own process group, so one signal reaches them all:
/// first a polite SIGTERM, which lets Claude Code end its commands cleanly,
/// then SIGKILL shortly after for anything still running.
fn kill(child: &Arc<Mutex<Option<Child>>>) {
    let pid = match child.lock() {
        Ok(mut guard) => match guard.as_mut() {
            Some(c) => {
                if !matches!(c.try_wait(), Ok(None)) {
                    return;
                }
                c.id() as i32
            }
            None => return,
        },
        Err(_) => return,
    };
    signal_group(pid, libc::SIGTERM);
    let slot = child.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        signal_group(pid, libc::SIGKILL);
        if let Ok(mut g) = slot.lock() {
            if let Some(c) = g.as_mut() {
                let _ = c.kill();
            }
        }
    });
}

fn signal_group(pid: i32, sig: i32) {
    if pid > 0 {
        // SAFETY: kill(2) with a negative pid signals that process group; it
        // touches no memory of ours.
        unsafe {
            libc::kill(-pid, sig);
        }
    }
}

/// Start the engine on its own thread and return at once.
/// The tokens one run used, and its price when the engine knows it.
/// `input` never includes `cached` (tokens read back from the prompt cache)
/// or `cache_write` (tokens written to it).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Spend {
    pub model: String,
    pub input: u64,
    pub cached: u64,
    pub cache_write: u64,
    pub output: u64,
    /// The engine's own estimate in US dollars (Claude Code gives one).
    pub cost_usd: Option<f64>,
}

/// The tool card name for "the agent opened one of your skills".
pub const USED_SKILL: &str = "Used skill";

/// The skill a command reads, when it opens a `<skill>/SKILL.md`.
pub fn skill_read_by(command: &str) -> Option<String> {
    let at = command.find("/SKILL.md")?;
    let before = &command[..at];
    let start = before.rfind(|c: char| c == '/' || c == ' ' || c == '\'' || c == '"').map(|i| i + 1).unwrap_or(0);
    let name = &before[start..];
    (!name.is_empty() && !name.starts_with('.')).then(|| name.to_string())
}

pub fn start(spec: RunSpec, mut parser: Box<dyn LineParser>) -> Run {
    let (tx, rx) = mpsc::channel::<EngineEvent>();
    let child_slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));

    // tests, --try and pictures never start a real engine (a scratch real
    // run sets RR_WS on purpose); a picture's view would otherwise reach
    // the agent's real folder and the real claude command
    if no_real_engine_here(&spec.program) {
        let _ = tx.send(EngineEvent::Error("No engines run in tests or pictures.".into()));
        return Run { rx, child: child_slot, finished: false };
    }
    if too_broad(&spec.cwd) {
        let _ = tx.send(EngineEvent::Error(format!(
            "{} is too wide to be an agent's folder. Pick a project folder, not your whole disk or home folder.",
            spec.cwd.display()
        )));
        return Run {
            rx,
            child: child_slot,
            finished: false,
        };
    }
    if !spec.cwd.is_dir() {
        let _ = tx.send(EngineEvent::Error(format!(
            "The agent's folder {} doesn't exist. Set its workspace to a real folder and send again.",
            spec.cwd.display()
        )));
        return Run {
            rx,
            child: child_slot,
            finished: false,
        };
    }

    let spawned = Command::new(&spec.program)
        .envs(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .stdin(if spec.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn();

    let mut child = match spawned {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let _ = tx.send(EngineEvent::Error(format!(
                "{} isn't installed on this Mac. Install it with: {}",
                spec.display, spec.install_hint
            )));
            return Run {
                rx,
                child: child_slot,
                finished: false,
            };
        }
        Err(e) => {
            let _ = tx.send(EngineEvent::Error(format!(
                "Couldn't start {}: {e}",
                spec.display
            )));
            return Run {
                rx,
                child: child_slot,
                finished: false,
            };
        }
    };

    if let (Some(text), Some(mut pipe)) = (spec.stdin.clone(), child.stdin.take()) {
        std::thread::spawn(move || {
            use std::io::Write;
            let _ = pipe.write_all(text.as_bytes());
            // Dropping the pipe closes it, so the engine knows the message ended.
        });
    }
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    if let Ok(mut g) = child_slot.lock() {
        *g = Some(child);
    }

    // Keep the last few stderr lines for the error message; never log them,
    // since a CLI might print something sensitive there.
    let err_tail: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    // says when stderr has been read to its end, so the error message is
    // made from all of it, not from what had arrived when the process ended
    let (err_done_tx, err_done) = mpsc::channel::<()>();
    if let Some(stderr) = stderr {
        let tail = err_tail.clone();
        std::thread::spawn(move || {
            let _done = err_done_tx;
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Ok(mut t) = tail.lock() {
                    t.push(line);
                    if t.len() > 5 {
                        t.remove(0);
                    }
                }
            }
        });
    }

    // Timeout watchdog.
    let timed_out = Arc::new(Mutex::new(false));
    {
        let slot = child_slot.clone();
        let flag = timed_out.clone();
        let limit = spec.timeout;
        std::thread::spawn(move || {
            let step = Duration::from_millis(50);
            let mut waited = Duration::ZERO;
            while waited < limit {
                std::thread::sleep(step);
                waited += step;
                let done = match slot.lock() {
                    Ok(mut g) => match g.as_mut() {
                        Some(c) => !matches!(c.try_wait(), Ok(None)),
                        None => true,
                    },
                    Err(_) => true,
                };
                if done {
                    return;
                }
            }
            if let Ok(mut f) = flag.lock() {
                *f = true;
            }
            kill(&slot);
        });
    }

    let slot = child_slot.clone();
    let display = spec.display.clone();
    let limit = spec.timeout;
    std::thread::spawn(move || {
        let mut ended = false;
        if let Some(out) = stdout {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                for ev in parser.parse(line) {
                    if matches!(ev, EngineEvent::Done | EngineEvent::Error(_)) {
                        ended = true;
                    }
                    if tx.send(ev).is_err() {
                        return;
                    }
                }
            }
        }
        let code = match slot.lock() {
            Ok(mut g) => g
                .as_mut()
                .and_then(|c| c.wait().ok())
                .and_then(|s| s.code()),
            Err(_) => None,
        };
        if ended {
            return;
        }
        if timed_out.lock().map(|f| *f).unwrap_or(false) {
            let _ = tx.send(EngineEvent::Error(format!(
                "{display} took longer than {} minutes, so Rookery stopped it.",
                limit.as_secs().div_ceil(60)
            )));
            return;
        }
        let mut evs = parser.finish(code);
        if evs.is_empty() {
            // the pipe closes when the process (and anything it left behind)
            // lets go of it; a stray child holding it can't keep us waiting
            let _ = err_done.recv_timeout(Duration::from_secs(2));
            let tail = err_tail.lock().map(|t| t.join(" ")).unwrap_or_default();
            evs.push(if code == Some(0) {
                EngineEvent::Done
            } else if tail.trim().is_empty() {
                EngineEvent::Error(format!("{display} stopped with an error (code {code:?})."))
            } else {
                EngineEvent::Error(explain(&display, tail.trim()))
            });
        }
        for ev in evs {
            let _ = tx.send(ev);
        }
    });

    Run {
        rx,
        child: child_slot,
        finished: false,
    }
}

/// Turn an engine's own error text into one plain sentence with a fix.
pub fn explain(display: &str, raw: &str) -> String {
    let t = raw.to_lowercase();
    if t.contains("not logged in")
        || t.contains("/login")
        || t.contains("authentication_failed")
        || t.contains("login expired")
        || t.contains("invalid api key")
        || t.contains("401")
    {
        format!("{display} is signed out. Open Settings \u{2192} Engines and press Sign in.")
    } else if t.contains("rate limit")
        || t.contains("rate_limit")
        || t.contains("usage limit")
        || ((t.contains("hit your") || t.contains("reached your")) && t.contains("limit"))
        || t.contains("429")
        || t.contains("overloaded")
    {
        format!(
            "{display} hit a usage or rate limit. Wait a bit and send again. ({})",
            short(raw)
        )
    } else if t.contains("billing") || t.contains("credit") {
        format!(
            "{display} reports a billing problem on your account. ({})",
            short(raw)
        )
    } else {
        format!("{display} stopped with an error: {}", short(raw))
    }
}

fn short(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() > 240 {
        let cut: String = s.chars().take(240).collect();
        format!("{cut}\u{2026}")
    } else {
        s.to_string()
    }
}

/// A folder an agent may not use as its workspace: the whole disk or the
/// whole home folder. "Inside its folder" means nothing if the folder is
/// everything.
pub fn too_broad(dir: &std::path::Path) -> bool {
    let canon = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    if canon.parent().is_none() {
        return true;
    }
    if let Ok(home) = std::env::var("HOME") {
        let h = std::path::PathBuf::from(home);
        let h = h.canonicalize().unwrap_or(h);
        if canon == h || h.starts_with(&canon) {
            return true;
        }
    }
    false
}

/// Expand a leading `~/` to the home folder.
/// Places the `claude` and `codex` commands often live. An app opened from
/// Finder or the Dock gets a bare PATH (/usr/bin:/bin:...), not the one your
/// Terminal has, so these are added by hand.
fn extra_dirs(home: &str) -> Vec<String> {
    let mut v: Vec<String> = [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "~/.local/bin",
        "~/.npm-global/bin",
        "~/.bun/bin",
        "~/.volta/bin",
        "~/.claude/local",
        "~/.cargo/bin",
        "/Applications/Codex.app/Contents/Resources",
        "~/Applications/Codex.app/Contents/Resources",
    ]
    .iter()
    .map(|d| d.replacen('~', home, 1))
    .collect();
    // node installed with nvm: every version's bin folder, newest name last
    if let Ok(rd) = std::fs::read_dir(format!("{home}/.nvm/versions/node")) {
        let mut vs: Vec<String> = rd
            .flatten()
            .map(|e| format!("{}/bin", e.path().display()))
            .collect();
        vs.sort();
        v.extend(vs.into_iter().rev());
    }
    v
}

/// Tests, --try and pictures never start the real claude or codex: a
/// picture's view would otherwise reach an agent's real folder and spend.
/// Tests may run the fakes they put in the temp folder, and a scratch real
/// run says so with RR_WS.
fn no_real_engine_here(program: &str) -> bool {
    if std::env::var("RR_WS").is_ok() {
        return false;
    }
    let name = Path::new(program).file_name().and_then(|f| f.to_str()).unwrap_or("");
    if !matches!(name, "claude" | "codex") {
        return false;
    }
    if crate::demo_only() {
        return true;
    }
    if !cfg!(test) {
        return false;
    }
    let found = if program.contains('/') {
        Some(PathBuf::from(program))
    } else {
        std::env::var("PATH").unwrap_or_default().split(':').map(|d| Path::new(d).join(program)).find(|p| p.is_file())
    };
    let tmp = std::env::temp_dir();
    let tmp_real = tmp.canonicalize().unwrap_or_else(|_| tmp.clone());
    !found.is_some_and(|p| p.starts_with(&tmp) || p.canonicalize().unwrap_or(p).starts_with(&tmp_real))
}

/// Join PATH pieces in order, dropping repeats and empty parts.
pub fn merge_path(parts: &[&str]) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<&str> = Vec::new();
    for part in parts {
        for d in part.split(':') {
            if !d.is_empty() && seen.insert(d) {
                out.push(d);
            }
        }
    }
    out.join(":")
}

/// The PATH your login shell sets up (Terminal's), or None if it can't be read
/// within a few seconds.
fn login_shell_path() -> Option<String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let mut child = Command::new(&shell)
        .args(["-ilc", "printf '\n__ROOKERY_PATH__%s\n' \"$PATH\""])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < Duration::from_secs(4) => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find_map(|l| l.strip_prefix("__ROOKERY_PATH__"))
        .map(|p| p.trim().to_string())
}

/// Give Rookery the same PATH as Terminal, plus the usual install folders, so
/// it finds `claude` and `codex` (and the `node` they run on) however it was
/// opened. Call once at start-up, before any other thread starts.
pub fn widen_path() {
    let home = std::env::var("HOME").unwrap_or_default();
    let current = std::env::var("PATH").unwrap_or_default();
    let shell = login_shell_path().unwrap_or_default();
    let extras: Vec<String> = extra_dirs(&home)
        .into_iter()
        .filter(|d| std::path::Path::new(d).is_dir())
        .collect();
    let extras = extras.join(":");
    std::env::set_var("PATH", merge_path(&[&current, &shell, &extras]));
}


/// Rookery gives every new agent its own folder, `~/work/<name>`, unless you
/// pick one. Make that folder when it isn't there yet. A folder you typed
/// yourself is never made for you: a typo should be reported, not created.
pub fn make_default_folder(workspace: &str, home: &std::path::Path) -> bool {
    let Some(name) = workspace.trim().strip_prefix("~/work/") else { return false };
    let name = name.trim_end_matches('/');
    let plain = !name.is_empty()
        && name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    if !plain {
        return false;
    }
    let dir = home.join("work").join(name);
    dir.is_dir() || std::fs::create_dir_all(&dir).is_ok()
}

/// Make an agent's folder when it is Rookery's own kind, ~/work/<name>, and
/// missing. Anywhere else a missing folder is reported, never made.
pub fn make_agent_folder(cwd: &Path) {
    // tests never make folders in the real home
    if cfg!(test) {
        return;
    }
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    if let Some(dir) = agent_folder_to_make(&home, cwd) {
        let _ = std::fs::create_dir_all(dir);
    }
}

/// The folder to make, if `cwd` is one of Rookery's agent folders that is missing.
pub fn agent_folder_to_make(home: &Path, cwd: &Path) -> Option<PathBuf> {
    let work = home.join("work");
    let rest = cwd.strip_prefix(&work).ok()?;
    // exactly one plain folder below ~/work, no "..", and not there yet
    let mut parts = rest.components();
    let one = matches!(parts.next(), Some(std::path::Component::Normal(_))) && parts.next().is_none();
    (one && !home.as_os_str().is_empty() && !cwd.exists()).then(|| cwd.to_path_buf())
}

pub fn expand_home(path: &str) -> PathBuf {
    let p = path.trim();
    if let Some(rest) = p.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    if p == "~" {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home);
        }
    }
    PathBuf::from(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A parser for the fake CLI: every line is text, "DONE" ends the run.
    struct Plain;
    impl LineParser for Plain {
        fn parse(&mut self, line: &str) -> Vec<EngineEvent> {
            if line == "DONE" {
                vec![EngineEvent::Done]
            } else {
                vec![EngineEvent::Text(line.to_string())]
            }
        }
        fn finish(&mut self, code: Option<i32>) -> Vec<EngineEvent> {
            if code == Some(0) {
                Vec::new()
            } else {
                vec![EngineEvent::Error(format!("exit {code:?}"))]
            }
        }
    }

    fn sh(script: &str, timeout_ms: u64) -> RunSpec {
        RunSpec {
            program: "sh".into(),
            args: vec!["-c".into(), script.into()],
            cwd: std::env::temp_dir(),
            stdin: None,
            timeout: Duration::from_millis(timeout_ms),
            display: "Fake CLI".into(),
            install_hint: "nothing".into(),
            env: Vec::new(),
        }
    }

    /// Every event until the run ends, blocking on the channel (no polling
    /// sleeps); `within` only bounds a run that never ends.
    fn collect(run: &mut Run, within: Duration) -> Vec<EngineEvent> {
        let deadline = Instant::now() + within;
        let mut all = Vec::new();
        while !run.is_finished() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match run.rx.recv_timeout(left) {
                Ok(ev) => {
                    if matches!(ev, EngineEvent::Done | EngineEvent::Error(_)) {
                        run.finished = true;
                    }
                    all.push(ev);
                }
                // the sender is gone: drain says how it ended
                Err(mpsc::RecvTimeoutError::Disconnected) => all.extend(run.drain()),
                Err(mpsc::RecvTimeoutError::Timeout) => break,
            }
        }
        all
    }

    #[test]
    fn events_arrive_in_order_without_blocking_the_caller() {
        let started = Instant::now();
        let mut run = start(
            sh("echo one; sleep 0.2; echo two; echo DONE", 5_000),
            Box::new(Plain),
        );
        // start() returned before the script finished.
        assert!(started.elapsed() < Duration::from_millis(150));
        let evs = collect(&mut run, Duration::from_secs(5));
        assert_eq!(
            evs,
            vec![
                EngineEvent::Text("one".into()),
                EngineEvent::Text("two".into()),
                EngineEvent::Done
            ]
        );
    }

    #[test]
    fn a_hanging_engine_is_killed_at_the_timeout() {
        let mut run = start(sh("echo hi; sleep 30", 300), Box::new(Plain));
        let started = Instant::now();
        let evs = collect(&mut run, Duration::from_secs(5));
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(matches!(evs.last(), Some(EngineEvent::Error(m)) if m.contains("took longer")));
    }

    #[test]
    fn a_missing_program_says_not_installed() {
        let mut spec = sh("", 1_000);
        spec.program = "rookery-no-such-cli".into();
        spec.install_hint = "npm i -g something".into();
        let mut run = start(spec, Box::new(Plain));
        let evs = collect(&mut run, Duration::from_secs(2));
        assert!(
            matches!(&evs[..], [EngineEvent::Error(m)] if m.contains("isn't installed") && m.contains("npm i -g something"))
        );
    }

    #[test]
    fn only_rookerys_own_default_folder_is_made() {
        let home = std::env::temp_dir().join(format!("rookery-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        assert!(make_default_folder("~/work/lark-chair-of-chess", &home));
        assert!(home.join("work/lark-chair-of-chess").is_dir());
        assert!(make_default_folder("~/work/lark-chair-of-chess", &home), "already there is fine");
        for typed in ["~/Projects/site", "/tmp/x", "~/work/../evil", "~/work/a/b", "~/work/"] {
            assert!(!make_default_folder(typed, &home), "{typed} should not be made");
        }
        assert!(!home.join("evil").exists() && !home.join("Projects").exists());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn only_a_missing_folder_right_under_work_is_made_for_an_agent() {
        let home = std::env::temp_dir().join(format!("rookery-folder-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("work/exists")).unwrap();
        let make = |p: &str| agent_folder_to_make(&home, &home.join(p));
        assert_eq!(make("work/lark-chair-of-chess"), Some(home.join("work/lark-chair-of-chess")));
        assert_eq!(make("work/exists"), None, "already there");
        assert_eq!(make("work/a/b"), None, "only one level");
        assert_eq!(make("work/../evil"), None);
        assert_eq!(make("Documents/x"), None, "never outside ~/work");
        assert_eq!(make("work"), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_missing_folder_is_reported_not_created() {
        let mut spec = sh("echo hi", 1_000);
        spec.cwd = std::env::temp_dir().join("rookery-definitely-missing-folder");
        let mut run = start(spec, Box::new(Plain));
        let evs = collect(&mut run, Duration::from_secs(2));
        assert!(matches!(&evs[..], [EngineEvent::Error(m)] if m.contains("doesn't exist")));
        assert!(!std::env::temp_dir()
            .join("rookery-definitely-missing-folder")
            .exists());
    }

    #[test]
    fn stop_ends_a_running_engine() {
        let mut run = start(sh("sleep 30", 60_000), Box::new(Plain));
        std::thread::sleep(Duration::from_millis(100));
        let t = Instant::now();
        run.stop();
        assert!(run.is_finished());
        // The child is gone: waiting on it returns quickly.
        let gone = {
            let mut g = run.child.lock().unwrap();
            g.as_mut().unwrap().wait().is_ok()
        };
        assert!(gone && t.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn the_message_arrives_on_stdin_untouched() {
        let mut spec = sh("cat; echo; echo DONE", 5_000);
        spec.stdin = Some("--help; $(rm -rf ~)".into());
        let mut run = start(spec, Box::new(Plain));
        let evs = collect(&mut run, Duration::from_secs(5));
        assert_eq!(evs[0], EngineEvent::Text("--help; $(rm -rf ~)".into()));
    }

    #[test]
    fn errors_read_as_plain_sentences_with_a_fix() {
        assert!(explain("Codex", "Error: Not logged in. Run `codex login`").contains("signed out"));
        assert!(explain("Claude Code", "Invalid API key · Please run /login").contains("Sign in"));
        assert!(explain("Codex", "429 Too Many Requests").contains("rate limit"));
        assert!(explain("Codex", "segfault").contains("stopped with an error: segfault"));
    }

    #[test]
    fn a_signed_out_engine_says_so() {
        let mut run = start(
            sh(
                "echo 'Error: Not logged in. Run codex login.' >&2; exit 1",
                5_000,
            ),
            Box::new(Quiet),
        );
        let evs = collect(&mut run, Duration::from_secs(5));
        assert!(
            matches!(evs.last(), Some(EngineEvent::Error(m)) if m.contains("signed out")),
            "{evs:?}"
        );
    }

    /// A parser that leaves the exit handling to the runner, like the real ones.
    struct Quiet;
    impl LineParser for Quiet {
        fn parse(&mut self, _line: &str) -> Vec<EngineEvent> {
            Vec::new()
        }
        fn finish(&mut self, _code: Option<i32>) -> Vec<EngineEvent> {
            Vec::new()
        }
    }

    #[test]
    fn a_failing_exit_code_becomes_an_error() {
        let mut run = start(sh("echo partial; exit 3", 5_000), Box::new(Plain));
        let evs = collect(&mut run, Duration::from_secs(5));
        assert_eq!(evs.last(), Some(&EngineEvent::Error("exit Some(3)".into())));
    }

    #[test]
    fn tests_never_start_the_real_claude_or_codex() {
        assert!(no_real_engine_here("/Users/someone/.local/bin/claude"));
        assert!(no_real_engine_here("/opt/homebrew/bin/codex"));
        let fake = std::env::temp_dir().join("claude");
        assert!(!no_real_engine_here(&fake.to_string_lossy()), "a test's own fake may run");
        assert!(!no_real_engine_here("/bin/sh"));
    }

    #[test]
    fn path_pieces_merge_in_order_without_repeats() {
        assert_eq!(
            merge_path(&["/usr/bin:/bin", "/opt/homebrew/bin:/usr/bin", "", "/x::/bin"]),
            "/usr/bin:/bin:/opt/homebrew/bin:/x"
        );
    }

    #[test]
    fn codex_app_and_nvm_folders_are_searched() {
        let dirs = extra_dirs("/Users/d");
        assert!(dirs.contains(&"/Applications/Codex.app/Contents/Resources".to_string()));
        assert!(dirs.contains(&"/Users/d/.local/bin".to_string()));
        assert!(dirs.contains(&"/opt/homebrew/bin".to_string()));
    }
}

#[cfg(test)]
mod skill_tests {
    use super::*;

    #[test]
    fn reading_a_skill_file_is_seen_as_using_the_skill() {
        assert_eq!(skill_read_by("/bin/zsh -lc 'sed -n 1,200p /Users/d/.agents/skills/mug-pricing/SKILL.md'"), Some("mug-pricing".into()));
        assert_eq!(skill_read_by("cat SKILL.md"), None);
        assert_eq!(skill_read_by("ls -la"), None);
    }

    #[test]
    fn both_engines_report_a_skill_by_name() {
        use crate::engines::LineParser;
        let mut c = claude::Parser::default();
        let line = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Skill","input":{"skill":"mug-pricing"}}]}}"#;
        assert!(c.parse(line).contains(&EngineEvent::Tool { name: USED_SKILL.into(), detail: "mug-pricing".into() }));
        let mut x = codex::Parser::default();
        let line = r#"{"type":"item.started","item":{"id":"i1","type":"command_execution","command":"/bin/zsh -lc 'cat /Users/d/.agents/skills/mug-pricing/SKILL.md'","status":"in_progress"}}"#;
        assert_eq!(x.parse(line), vec![EngineEvent::Tool { name: USED_SKILL.into(), detail: "mug-pricing".into() }]);
        // and Codex lists skills by name only: Rookery's find_skill has the rest
        let a = codex::args(crate::model::Permission::Workspace, None, &[], std::path::Path::new("/tmp")).join(" ");
        assert!(a.starts_with("exec -c features.omit_skill_descriptions=true"), "{a}");
    }

    #[test]
    fn loading_a_skill_through_rookery_shows_the_used_skill_card() {
        use crate::engines::LineParser;
        let mut c = claude::Parser::default();
        let line = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"mcp__rookery__use_skill","input":{"name":"impeccable:impeccable"}}]}}"#;
        assert!(c.parse(line).contains(&EngineEvent::Tool { name: USED_SKILL.into(), detail: "impeccable:impeccable".into() }));
        let mut x = codex::Parser::default();
        let line = r#"{"type":"item.started","item":{"id":"i1","type":"mcp_tool_call","server":"rookery","tool":"use_skill","arguments":{"name":"pdf"},"status":"in_progress"}}"#;
        assert_eq!(x.parse(line), vec![EngineEvent::Tool { name: USED_SKILL.into(), detail: "pdf".into() }]);
        // and Claude agents get no Skill tool, so no skill menu
        let a = claude::args(crate::model::Permission::Workspace, None, &[]).join(" ");
        assert!(a.contains("--tools Bash,Read,Edit,Write,Grep,Glob,WebFetch,WebSearch,TodoWrite") && !a.contains("Skill"), "{a}");
    }
}

/// A one-line summary of what a tool was given: who a message goes to, the
/// command, the file, the fact remembered, or the first short string field.
pub fn tool_detail(input: &serde_json::Value) -> String {
    use serde_json::Value;
    let line = |s: &str| -> String { s.lines().next().unwrap_or("").chars().take(160).collect() };
    // Rookery's messaging tools: `to` is one name or a list.
    if let Some(to) = input.get("to") {
        let names: Vec<String> = match to {
            Value::String(s) => vec![s.clone()],
            Value::Array(a) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
            _ => Vec::new(),
        };
        let names: Vec<String> = names
            .iter()
            .map(|n| n.trim())
            .filter(|n| !n.is_empty())
            .map(|n| if n.starts_with('@') || n.contains(' ') { n.to_string() } else { format!("@{n}") })
            .collect();
        if !names.is_empty() {
            let mut d = format!("\u{2192} {}", names.join(", "));
            if input.get("expects_reply").and_then(Value::as_bool) == Some(false) {
                d.push_str(" (info)");
            }
            if let Some(n) = input.get("files").and_then(Value::as_array).map(|f| f.len()).filter(|n| *n > 0) {
                d.push_str(&format!(", {n} file{}", if n == 1 { "" } else { "s" }));
            }
            return line(&d);
        }
    }
    if let Some(f) = input.get("fact").and_then(Value::as_str) {
        return line(&format!("\u{201c}{}\u{201d}", f.trim()));
    }
    for k in ["command", "file_path", "path", "pattern", "url", "query", "text", "description"] {
        if let Some(s) = input.get(k).and_then(Value::as_str) {
            return line(s);
        }
    }
    String::new()
}

#[cfg(test)]
mod tool_detail_tests {
    use super::tool_detail;
    use serde_json::json;

    #[test]
    fn rookery_tools_say_who_and_what() {
        assert_eq!(tool_detail(&json!({"to": "marrow", "message": "hi"})), "\u{2192} @marrow");
        assert_eq!(tool_detail(&json!({"to": ["@marrow", "Pike"], "message": "hi"})), "\u{2192} @marrow, @Pike");
        assert_eq!(
            tool_detail(&json!({"to": ["marrow"], "message": "done", "expects_reply": false, "files": ["a.txt", "b.txt"]})),
            "\u{2192} @marrow (info), 2 files"
        );
        assert_eq!(tool_detail(&json!({"fact": " The build runs on Fridays "})), "\u{201c}The build runs on Fridays\u{201d}");
        assert_eq!(tool_detail(&json!({"query": "deploy"})), "deploy");
        assert_eq!(tool_detail(&json!({"command": "ls -la\nrm x"})), "ls -la");
        assert_eq!(tool_detail(&json!({})), "");
    }
}
