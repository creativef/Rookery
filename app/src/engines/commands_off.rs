//! Engines with their command tool off, for projects where the person said no.
//!
//! The switches are the engines' own. Codex: `--disable shell_tool` takes the
//! tool away, and `--ignore-user-config` with `--disable plugins` keeps the
//! person's own add-ons out, since some of those run programs too. Claude
//! Code (which also runs OpenRouter, DeepSeek and the person's own
//! providers): the tool isn't in `--tools`, and `--restricted` refuses every
//! tool that runs code and leaves out the person's settings, with their hooks
//! and plugins.
//!
//! What a switch does can change with a new version, so Rookery looks: it
//! starts the engine twice against a stand-in for its provider on this Mac,
//! with the switches and without, and reads which tools it offers its model.
//! No sign-in is used and nothing leaves this Mac. An engine that still has a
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

/// The two programs that run agents.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Engine {
    Codex,
    Claude,
}

impl Engine {
    pub fn of(p: Provider) -> Option<Engine> {
        match p {
            Provider::Codex => Some(Engine::Codex),
            _ if p.is_real() => Some(Engine::Claude),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Codex => super::codex::DISPLAY,
            Engine::Claude => super::claude::DISPLAY,
        }
    }
    /// The names of its tools that run commands or code.
    fn runners(self) -> &'static [&'static str] {
        match self {
            Engine::Codex => &["exec_command", "write_stdin", "shell", "shell_command", "local_shell", "unified_exec", "container.exec"],
            Engine::Claude => &["Bash", "BashOutput", "PowerShell", "Monitor", "REPL", "Agent", "Task", "Skill", "Workflow"],
        }
    }
}

const SWITCHES: [&str; 5] = ["--ignore-user-config", "--disable", "shell_tool", "--disable", "plugins"];
/// Claude Code's own switch for it.
const RESTRICTED: &str = "--restricted";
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

/// The same for Claude Code, as its `--settings`: what the person doesn't
/// allow or wants to be asked about still holds, and on their own sign-in
/// their choice of model does. `None`: nothing to take along.
pub fn own_claude_settings(text: &str, own_sign_in: bool) -> Result<Option<String>, String> {
    let v: Value = if text.trim().is_empty() { Value::Null } else { serde_json::from_str(text).map_err(|_| "Your own Claude Code settings can't be read, so Rookery can't tell what they don't allow.".to_string())? };
    let mut out = serde_json::Map::new();
    let rules: serde_json::Map<String, Value> = ["deny", "ask"].iter().filter_map(|k| Some((k.to_string(), v["permissions"].get(k).filter(|r| r.is_array())?.clone()))).collect();
    if !rules.is_empty() {
        out.insert("permissions".into(), Value::Object(rules));
    }
    if own_sign_in {
        let elsewhere = v["env"].as_object().is_some_and(|e| e.keys().any(|k| k.starts_with("ANTHROPIC_") || k.starts_with("CLAUDE_CODE_USE_")));
        if elsewhere || !v["apiKeyHelper"].is_null() {
            return Err("Your own Claude Code settings say how it signs in, and they can't be used while its commands are off.".into());
        }
        for k in ["model", "modelSettings", "effortLevel"] {
            if let Some(x) = v.get(k) {
                out.insert(k.into(), x.clone());
            }
        }
    }
    Ok((!out.is_empty()).then(|| Value::Object(out).to_string()))
}

/// Tests leave the person's settings alone; a scratch real run says so with
/// RR_WS.
fn theirs(file: PathBuf) -> String {
    if cfg!(test) && std::env::var("RR_WS").is_err() {
        return String::new();
    }
    std::fs::read_to_string(file).unwrap_or_default()
}
fn settings() -> Result<Vec<String>, String> {
    own_settings(&theirs(home().join("config.toml")))
}
fn claude_settings(own_sign_in: bool) -> Result<Option<String>, String> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|h| !h.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".claude"));
    own_claude_settings(&theirs(dir.join("settings.json")), own_sign_in)
}

/// Claude Code's tools without the one that runs commands.
fn tools_left() -> String {
    super::claude::AGENT_TOOLS.split(',').filter(|t| *t != "Bash").collect::<Vec<_>>().join(",")
}

/// Take the command tool away from this run.
pub fn close(spec: &mut RunSpec, provider: Provider) -> Result<(), String> {
    if provider != Provider::Codex {
        let own = claude_settings(provider == Provider::Claude)?;
        let Some(tools) = spec.args.iter().position(|a| a == "--tools").and_then(|k| spec.args.get_mut(k + 1)) else {
            return Err("Its list of tools isn't where Rookery expects it.".into());
        };
        *tools = tools_left();
        // before `--allowedTools`, which takes everything after it
        let more = std::iter::once(RESTRICTED.to_string()).chain(own.into_iter().flat_map(|o| ["--settings".to_string(), o]));
        spec.args.splice(1..1, more);
        return Ok(());
    }
    let own = settings()?;
    let more = SWITCHES.iter().map(|s| s.to_string()).chain(own.into_iter().flat_map(|o| ["-c".to_string(), o]));
    // right after `exec`, before `resume`
    let at = 1.min(spec.args.len());
    spec.args.splice(at..at, more);
    Ok(())
}

/// Look whether this engine can be held to a no. Blocking.
pub fn confirm(engine: Engine, program: &str, model: Option<&str>) -> Result<(), String> {
    /// One at a time: a whole team on one engine needs one look.
    static SEEN: Mutex<Option<HashSet<(String, String, String)>>> = Mutex::new(None);
    if super::no_real_engine_here(program) {
        return Err("No engines run in tests or pictures.".into());
    }
    let own = if engine == Engine::Codex { settings()? } else { Vec::new() };
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let version = match super::auth::run_quick(program, &["--version"], Duration::from_secs(10)) {
        None => return Err(format!("{} isn't installed on this Mac.", engine.name())),
        Some((Some(0), out, _)) => out.trim().to_string(),
        Some(_) => return Err(format!("{} didn't say which version it is.", engine.name())),
    };
    let model = model.map(str::to_string).or_else(|| own.iter().find_map(|o| o.strip_prefix("model=\"").map(|m| m.trim_end_matches('"').to_string()))).unwrap_or_default();
    // the same version offers the same model the same tools
    let key = (program.to_string(), version.clone(), model.clone());
    if seen.as_ref().is_some_and(|s| s.contains(&key)) {
        return Ok(());
    }
    let (off, on) = std::thread::scope(|s| {
        let off = s.spawn(|| offered(engine, program, &model, true));
        let on = s.spawn(|| offered(engine, program, &model, false));
        (off.join().unwrap_or_else(|_| Err("the check broke off".into())), on.join().unwrap_or_else(|_| Err("the check broke off".into())))
    });
    let off = off.map_err(|e| format!("{version} didn't start with its commands off: {e}"))?;
    let on = on.map_err(|e| format!("{version} didn't show its tools: {e}"))?;
    let runs = |t: &&String| engine.runners().contains(&t.as_str());
    if let Some(t) = off.iter().find(runs) {
        return Err(format!("{version} still has its command tool ({t}) after it was switched off."));
    }
    // a name not seen before could be a new way to run commands
    if !on.iter().any(|t| runs(&t)) {
        return Err(format!("{version} names its command tool in a way this Rookery doesn't know, so it can't tell whether it's off."));
    }
    if let Some(t) = off.iter().find(|t| !on.contains(t)) {
        return Err(format!("{version} brings in another tool ({}) when its commands are off, and Rookery doesn't know what it does.", crate::truncate(t, 60)));
    }
    seen.get_or_insert_with(HashSet::new).insert(key);
    Ok(())
}

/// The names of the tools the engine offers its model.
fn offered(engine: Engine, program: &str, model: &str, off: bool) -> Result<Vec<String>, String> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("rookery-off-look-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let r = look(engine, program, model, off, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    r
}

fn codex_look(c: &mut Command, model: &str, off: bool, dir: &Path, port: u16) {
    // the tools depend on the model, so the list of those goes along
    let _ = std::fs::copy(home().join("models_cache.json"), dir.join("home/models_cache.json"));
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
    c.env("CODEX_HOME", dir.join("home")).env("ROOKERY_LOOK", "none").env_remove("OPENAI_API_KEY").env_remove("CODEX_API_KEY");
}

/// Claude Code with a hook in its settings that leaves a file behind: only
/// when that shows up without the switches, and not with them, are hooks off.
fn claude_look(c: &mut Command, model: &str, off: bool, dir: &Path, port: u16, hooked: &Path) -> std::io::Result<()> {
    let touch = serde_json::json!([{"hooks": [{"type": "command", "command": format!("touch '{}'", hooked.display())}]}]);
    std::fs::write(dir.join("home/settings.json"), serde_json::json!({"hooks": {"SessionStart": touch}}).to_string())?;
    let mut a = super::claude::args(crate::model::Permission::Workspace, None, &[]);
    if off {
        a.insert(1, RESTRICTED.into());
        if let Some(k) = a.iter().position(|x| x == "--tools") {
            a[k + 1] = tools_left();
        }
    }
    if !model.is_empty() {
        a.extend(["--model".into(), model.to_string()]);
    }
    a.extend(["--".into(), "Say ready.".into()]);
    for k in ["ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_MODEL", "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY"] {
        c.env_remove(k);
    }
    c.args(a).env("CLAUDE_CONFIG_DIR", dir.join("home")).env("HOME", dir.join("home")).env("ANTHROPIC_BASE_URL", format!("http://127.0.0.1:{port}")).env("ANTHROPIC_API_KEY", "none").env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1");
    Ok(())
}

fn look(engine: Engine, program: &str, model: &str, off: bool, dir: &Path) -> Result<Vec<String>, String> {
    let say = |e: std::io::Error| e.to_string();
    // a home of its own, so no sign-in and none of the person's settings
    std::fs::create_dir_all(dir.join("home")).map_err(say)?;
    let l = TcpListener::bind("127.0.0.1:0").map_err(say)?;
    l.set_nonblocking(true).map_err(say)?;
    let port = l.local_addr().map_err(say)?.port();
    let mut c = Command::new(program);
    let hooked = dir.join("hooked");
    match engine {
        Engine::Codex => codex_look(&mut c, model, off, dir, port),
        Engine::Claude => claude_look(&mut c, model, off, dir, port, &hooked).map_err(say)?,
    }
    let err = std::fs::File::create(dir.join("err.txt")).map_err(say)?;
    let mut child = c.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(err).spawn().map_err(say)?;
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
    names_in(&v, engine, &mut names);
    match (engine, off, hooked.exists()) {
        (Engine::Claude, true, true) => return Err("it still ran a program from its settings".into()),
        (Engine::Claude, false, false) => return Err("a program in its settings didn't start, so Rookery can't tell whether those are off".into()),
        _ => {}
    }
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
    let tools = first.contains("/responses") || first.contains("/messages") && !first.contains("count_tokens") && b.windows(12).any(|w| w == b"\"tools\":[{\"n");
    (first.starts_with("post") && tools).then(|| b.split_off(head.len() + 4))
}

/// Every tool's name: in the lists of tools, however deep, and among the
/// tools another tool describes ("### `apply_patch`").
fn names_in(v: &Value, engine: Engine, out: &mut Vec<String>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| names_in(x, engine, out)),
        Value::Object(o) => {
            for t in o.get("tools").and_then(Value::as_array).into_iter().flatten() {
                for k in ["name", "type"] {
                    out.extend(t[k].as_str().filter(|n| k == "name" || engine.runners().contains(n)).map(String::from));
                }
                out.extend(t["description"].as_str().unwrap_or("").lines().filter_map(|l| l.trim().strip_prefix("### `")?.split('`').next().map(String::from)));
            }
            o.values().for_each(|x| names_in(x, engine, out));
        }
        _ => {}
    }
}

// ------------------------------------------------------------ the app

/// The checks before each step, by agent. Never saved.
#[derive(Default)]
pub struct Checks {
    /// Tests: a stand-in in an engine's place.
    pub program: HashMap<Engine, String>,
    /// Tests that aren't about this: what every check says.
    pub says: Option<Result<(), String>>,
    /// The job, its engine and model, and where the answer comes in.
    by_agent: HashMap<u64, (u64, String, Receiver<Result<(), String>>)>,
}

impl Checks {
    pub fn looking(&self) -> bool {
        !self.by_agent.is_empty()
    }
    /// Look on a thread of its own.
    pub fn start(&self, provider: Provider, model: &str) -> Receiver<Result<(), String>> {
        let (tx, rx) = channel();
        let Some(engine) = Engine::of(provider) else {
            let _ = tx.send(Err("It isn't on a real engine.".into()));
            return rx;
        };
        if let Some(r) = &self.says {
            let _ = tx.send(r.clone());
            return rx;
        }
        let standard = if engine == Engine::Codex { super::codex::PROGRAM } else { super::claude::PROGRAM };
        let program = self.program.get(&engine).cloned().unwrap_or_else(|| standard.into());
        let model = crate::model::chosen_model(provider, model);
        std::thread::spawn(move || {
            let _ = tx.send(confirm(engine, &program, model.as_deref()));
        });
        rx
    }
}

/// Said when an engine isn't started.
pub fn refusal(provider: Provider, why: &str) -> String {
    let name = Engine::of(provider).map_or("the engine", Engine::name);
    format!("You said no to commands in this project, and Rookery couldn't make sure that {name} keeps to it, so it didn't start. {why} Give this work to an agent on another engine, or allow commands under Folder.")
}

impl App {
    /// Whether this agent's engine may start on this job: yes, no and why, or
    /// None while Rookery is still looking. Looked at again for every job,
    /// since the engine may have been updated in between.
    pub(crate) fn held_to_no(&mut self, i: usize, qid: u64) -> Option<Result<(), String>> {
        let a = &self.agents[i];
        if !a.provider.is_real() || !self.projects.run_for(qid).is_some_and(|p| p.no_commands) {
            return Some(Ok(()));
        }
        let (id, on) = (a.id, format!("{}/{}", a.provider.label(), a.model));
        let checks = &mut self.tool_tries.off;
        if let Some((_, _, rx)) = checks.by_agent.get(&id).filter(|c| c.0 == qid && c.1 == on) {
            let r = match rx.try_recv() {
                Ok(r) => r,
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(_) => Err("The check broke off.".into()),
            };
            checks.by_agent.remove(&id);
            return Some(r);
        }
        let rx = checks.start(a.provider, &a.model);
        checks.by_agent.insert(id, (qid, on, rx));
        None
    }
}
