//! Codex with its command tool off, for projects where the person said no.
//!
//! Three switches, all Codex's own: `--disable shell_tool` takes the tool
//! away, and `--ignore-user-config` with `--disable plugins` keeps the
//! person's own add-ons out, since some of those run programs too.
//!
//! What a switch does can change with a new Codex, so Rookery looks: it
//! starts Codex twice against a stand-in for OpenAI on this Mac, with the
//! switches and without, and reads which tools Codex offers its model. No
//! sign-in is used and nothing leaves this Mac. A Codex that still offers a
//! way to run commands, or doesn't show it, isn't started.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::RunSpec;
use crate::model::App;
use crate::providers::Provider;

const SWITCHES: [&str; 5] = ["--ignore-user-config", "--disable", "shell_tool", "--disable", "plugins"];
/// The names Codex has for tools that run commands.
const RUNNERS: [&str; 7] = ["exec_command", "write_stdin", "shell", "shell_command", "local_shell", "unified_exec", "container.exec"];
const LIMIT: Duration = Duration::from_secs(30);

fn home() -> PathBuf {
    std::env::var_os("CODEX_HOME").filter(|h| !h.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".codex"))
}

/// The person's own choices that go along although their settings stay out:
/// the model, how hard it thinks, the speed, and where its sign-in is kept
/// (only the place: "file" or "keyring"). Err: something in there can't
/// be left out.
pub fn own_settings(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for l in text.lines().map(str::trim).take_while(|l| !l.starts_with('[')) {
        let Some((k, v)) = l.split_once('=') else { continue };
        let k = k.trim();
        let v = v.trim().strip_prefix('"').and_then(|v| v.split_once('"')).map(|v| v.0).filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:/".contains(c)));
        match (k, v) {
            ("model_provider", v) if v != Some("openai") => return Err("Your own Codex settings send its work to another provider, and they can't be used while its commands are off.".into()),
            ("model" | "model_reasoning_effort" | "service_tier" | "cli_auth_credentials_store", Some(v)) => out.push(format!("{k}=\"{v}\"")),
            _ => {}
        }
    }
    Ok(out)
}

fn settings() -> Result<Vec<String>, String> {
    // a scratch real run says so with RR_WS
    if cfg!(test) && std::env::var("RR_WS").is_err() {
        return Ok(Vec::new());
    }
    own_settings(&std::fs::read_to_string(home().join("config.toml")).unwrap_or_default())
}

/// Take the command tool away from this run.
pub fn close(spec: &mut RunSpec) -> Result<(), String> {
    let own = settings()?;
    let more = SWITCHES.iter().map(|s| s.to_string()).chain(own.into_iter().flat_map(|o| ["-c".to_string(), o]));
    // right after `exec`, before `resume`
    let at = 1.min(spec.args.len());
    spec.args.splice(at..at, more);
    Ok(())
}

/// Look whether this Codex can be held to a no. Blocking.
pub fn confirm(program: &str, model: Option<&str>) -> Result<(), String> {
    static SEEN: Mutex<Option<HashSet<(String, String, String)>>> = Mutex::new(None);
    if super::no_real_engine_here(program) {
        return Err("No engines run in tests or pictures.".into());
    }
    let own = settings()?;
    let version = match super::auth::run_quick(program, &["--version"], Duration::from_secs(10)) {
        None => return Err("Codex isn't installed on this Mac.".into()),
        Some((Some(0), out, _)) => out.trim().to_string(),
        Some(_) => return Err("Codex didn't say which version it is.".into()),
    };
    let model = model.map(str::to_string).or_else(|| own.iter().find_map(|o| o.strip_prefix("model=\"").map(|m| m.trim_end_matches('"').to_string()))).unwrap_or_default();
    // the same version offers the same model the same tools
    let key = (program.to_string(), version.clone(), model.clone());
    if SEEN.lock().is_ok_and(|s| s.as_ref().is_some_and(|s| s.contains(&key))) {
        return Ok(());
    }
    let (off, on) = std::thread::scope(|s| {
        let off = s.spawn(|| offered(program, &model, true));
        let on = s.spawn(|| offered(program, &model, false));
        (off.join().unwrap_or_else(|_| Err("the check broke off".into())), on.join().unwrap_or_else(|_| Err("the check broke off".into())))
    });
    let off = off.map_err(|e| format!("{version} didn't start with its commands off: {e}"))?;
    let on = on.map_err(|e| format!("{version} didn't show its tools: {e}"))?;
    if let Some(t) = off.iter().find(|t| RUNNERS.contains(&t.as_str())) {
        return Err(format!("{version} still has its command tool ({t}) after it was switched off."));
    }
    // a name not seen before could be a new way to run commands
    if !on.iter().any(|t| RUNNERS.contains(&t.as_str())) {
        return Err(format!("{version} names its command tool in a way this Rookery doesn't know, so it can't tell whether it's off."));
    }
    if let Some(t) = off.iter().find(|t| !on.contains(t)) {
        return Err(format!("{version} brings in another tool ({}) when its commands are off, and Rookery doesn't know what it does.", crate::truncate(t, 60)));
    }
    if let Ok(mut s) = SEEN.lock() {
        s.get_or_insert_with(HashSet::new).insert(key);
    }
    Ok(())
}

/// The names of the tools Codex offers its model.
fn offered(program: &str, model: &str, off: bool) -> Result<Vec<String>, String> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("rookery-codex-look-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let r = look(program, model, off, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    r
}

fn look(program: &str, model: &str, off: bool, dir: &Path) -> Result<Vec<String>, String> {
    let say = |e: std::io::Error| e.to_string();
    // a home of its own, so no sign-in and no settings; only the list of
    // models goes along, since the tools depend on the model
    std::fs::create_dir_all(dir.join("home")).map_err(say)?;
    let _ = std::fs::copy(home().join("models_cache.json"), dir.join("home/models_cache.json"));
    let l = TcpListener::bind("127.0.0.1:0").map_err(say)?;
    l.set_nonblocking(true).map_err(say)?;
    let port = l.local_addr().map_err(say)?.port();
    let mut c = Command::new(program);
    c.arg("exec");
    if off {
        c.args(SWITCHES);
    }
    c.args(["--json", "--ephemeral", "--skip-git-repo-check", "--sandbox", "read-only", "-c", "model_provider=\"look\"", "-c"]);
    c.arg(format!("model_providers.look={{name=\"look\",base_url=\"http://127.0.0.1:{port}/v1\",env_key=\"ROOKERY_LOOK\",wire_api=\"responses\"}}"));
    if !model.is_empty() {
        c.args(["-m", model]);
    }
    c.arg("-C").arg(dir).arg("Say ready.");
    let err = std::fs::File::create(dir.join("err.txt")).map_err(say)?;
    let mut child = c.env("CODEX_HOME", dir.join("home")).env("ROOKERY_LOOK", "none").env_remove("OPENAI_API_KEY").env_remove("CODEX_API_KEY").current_dir(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(err).spawn().map_err(say)?;
    let begin = Instant::now();
    let got = loop {
        if let Ok((s, _)) = l.accept() {
            if let Some(b) = answer(s) {
                break Ok(b);
            }
        } else if matches!(child.try_wait(), Ok(Some(_))) {
            let e = std::fs::read_to_string(dir.join("err.txt")).unwrap_or_default();
            let e = e.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("it stopped without a word");
            break Err(crate::truncate(e, 160));
        } else if begin.elapsed() > LIMIT {
            break Err("it took too long".into());
        } else {
            std::thread::sleep(Duration::from_millis(15));
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    let v: Value = serde_json::from_slice(&got?).map_err(|_| "its request can't be read".to_string())?;
    let mut names = Vec::new();
    names_in(&v, &mut names);
    if names.is_empty() { Err("it offered no tools at all".into()) } else { Ok(names) }
}

/// Read one request. Its body, when it's the one with the tools.
fn answer(mut s: TcpStream) -> Option<Vec<u8>> {
    let _ = s.set_nonblocking(false);
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let mut b = Vec::new();
    let mut part = [0u8; 16 * 1024];
    let (head, len) = loop {
        if let Some(at) = b.windows(4).position(|w| w == b"\r\n\r\n") {
            let h = String::from_utf8_lossy(&b[..at]).to_lowercase();
            let len = h.lines().find_map(|l| l.strip_prefix("content-length:")?.trim().parse::<usize>().ok()).unwrap_or(0);
            break (h, at + 4 + len.min(16 << 20));
        }
        let n = s.read(&mut part).ok().filter(|n| *n > 0 && b.len() < 1 << 20)?;
        b.extend_from_slice(&part[..n]);
    };
    while b.len() < len {
        let n = s.read(&mut part).ok().filter(|n| *n > 0)?;
        b.extend_from_slice(&part[..n]);
    }
    let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let first = head.lines().next().unwrap_or("");
    (first.starts_with("post") && first.contains("/responses")).then(|| b.split_off(head.len() + 4))
}

/// Every tool's name: in the lists of tools, however deep, and among the
/// tools another tool describes ("### `apply_patch`").
fn names_in(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| names_in(x, out)),
        Value::Object(o) => {
            for t in o.get("tools").and_then(Value::as_array).into_iter().flatten() {
                for k in ["name", "type"] {
                    out.extend(t[k].as_str().filter(|n| k == "name" || RUNNERS.contains(n)).map(String::from));
                }
                out.extend(t["description"].as_str().unwrap_or("").lines().filter_map(|l| l.trim().strip_prefix("### `")?.split('`').next().map(String::from)));
            }
            o.values().for_each(|x| names_in(x, out));
        }
        _ => {}
    }
}

// ------------------------------------------------------------ the app

/// The checks before Codex's steps, by agent. Never saved.
#[derive(Default)]
pub struct Checks {
    /// Tests: a stand-in in Codex's place.
    pub program: Option<String>,
    /// The job, its model, and where the answer comes in.
    by_agent: HashMap<u64, (u64, String, Receiver<Result<(), String>>)>,
}

impl Checks {
    pub fn program(&self) -> String {
        self.program.clone().unwrap_or_else(|| super::codex::PROGRAM.into())
    }
    pub fn looking(&self) -> bool {
        !self.by_agent.is_empty()
    }
}

/// Said when Codex isn't started.
pub fn refusal(why: &str) -> String {
    format!("You said no to commands in this project, and Rookery couldn't make sure that Codex keeps to it, so it didn't start. {why} Give this work to an agent on another engine, or allow commands under Folder.")
}

impl App {
    /// Whether Codex may start on this job: yes, no and why, or None while
    /// Rookery is still looking. Looked at again for every job, since Codex
    /// may have been updated in between.
    pub(crate) fn codex_held(&mut self, i: usize, qid: u64) -> Option<Result<(), String>> {
        let a = &self.agents[i];
        if a.provider != Provider::Codex || !self.projects.run_for(qid).is_some_and(|p| p.no_commands) {
            return Some(Ok(()));
        }
        let (id, model) = (a.id, a.model.clone());
        let checks = &mut self.tool_tries.codex;
        if let Some((_, _, rx)) = checks.by_agent.get(&id).filter(|c| c.0 == qid && c.1 == model) {
            let r = match rx.try_recv() {
                Ok(r) => r,
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(_) => Err("The check broke off.".into()),
            };
            checks.by_agent.remove(&id);
            return Some(r);
        }
        let (tx, rx) = channel();
        let (program, m) = (checks.program(), crate::model::chosen_model(Provider::Codex, &model));
        std::thread::spawn(move || {
            let _ = tx.send(confirm(&program, m.as_deref()));
        });
        checks.by_agent.insert(id, (qid, model, rx));
        None
    }
}
