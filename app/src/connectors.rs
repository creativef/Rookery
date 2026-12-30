// Rookery — connectors: MCP servers the person adds for agents.
//
// A connector is a tool server (GitHub, Notion, a database, a folder…)
// given to chosen agents, or to every member answering in chosen rooms.
// Its secrets (tokens, a database address) go in the Keychain, never in
// state.json, a command line or a log: the server is started through
// Rookery (`rookery --connector-proxy <id> -- <command>`), which asks the
// app for the secrets over the agent's own bridge socket and hands them to
// the server's environment.
//
// The same pass-through gates every tool call, as Rookery does for the
// browser:
// - a run started by another agent's message can't use connectors;
// - at Ask first each tool waits for the person (Allow once, Always for
//   that tool, Decline);
// - arguments that carry a key-like value are refused (nothing leaves that
//   way).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One connector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Connector {
    pub id: u64,
    pub name: String,
    /// The catalog entry it came from ("github", …), or "custom".
    pub from: String,
    pub command: String,
    pub args: Vec<String>,
    /// Environment variables whose values are in the Keychain.
    pub secrets: Vec<String>,
    /// Agents that get it in every run.
    pub agents: Vec<u64>,
    /// Rooms whose members get it while answering there.
    pub rooms: Vec<u64>,
    pub on: bool,
    /// Tools allowed at Ask first without asking again: (agent, tool).
    #[serde(default)]
    pub always: Vec<(u64, String)>,
    /// How far it may go (least access for new ones).
    #[serde(default)]
    pub allow: crate::addons::Allow,
    /// When agents used it: time, agent, kind of action. Never content.
    #[serde(default)]
    pub uses: Vec<crate::addons::Use>,
    /// The last "Test it": worked, and what it said.
    #[serde(default)]
    pub tested: Option<(bool, String)>,
}

/// A tool call that waits for the person.
#[derive(Clone, Debug, PartialEq)]
pub struct GateAsk {
    pub name: String,
    /// Sending, deleting, changing events: asks whatever the mode, and
    /// never offers "Always".
    pub must: bool,
    /// What the card shows in full (recipients, subject, body), when `must`.
    pub detail: String,
    /// Asked because this run already read mail, events or files.
    pub after_read: bool,
}

/// A catalog entry: a known server and what it needs.
pub struct Known {
    pub key: &'static str,
    pub name: &'static str,
    #[allow(dead_code)] // the Add-ons page reads addons::ABOUT
    pub what: &'static str,
    pub command: &'static str,
    pub args: &'static [&'static str],
    /// (environment variable, what to paste)
    pub secrets: &'static [(&'static str, &'static str)],
}

pub const CATALOG: &[Known] = &[
    Known { key: "gmail", name: "Gmail", what: "Read your mail and write drafts; sending always asks you.", command: "@mail", args: &[], secrets: &[("ROOKERY_MAIL_ADDRESS", "Your Gmail address"), ("GMAIL_APP_PASSWORD", "The app password (16 letters)")] },
    Known { key: "calendar", name: "Google Calendar", what: "See the events on one calendar. Read only.", command: "@calendar", args: &[], secrets: &[("ICAL_URL", "The secret address in iCal format")] },
    Known { key: "gmail-google", name: "Gmail (Google's own)", what: "Your mailbox through Google's server for agents. Sending, deleting and filters always ask you.", command: "@remote", args: &[crate::addons::GMAIL_MCP], secrets: &[("ROOKERY_CLIENT_ID", "The OAuth client ID"), ("ROOKERY_CLIENT_SECRET", "The OAuth client secret")] },
    Known { key: "calendar-google", name: "Google Calendar (Google's own)", what: "Your calendars through Google's server for agents. Adding, changing and deleting events always ask you.", command: "@remote", args: &[crate::addons::CALENDAR_MCP], secrets: &[("ROOKERY_CLIENT_ID", "The OAuth client ID"), ("ROOKERY_CLIENT_SECRET", "The OAuth client secret")] },
    Known { key: "drive-google", name: "Google Drive", what: "Your Drive through Google's server for agents. Sharing and deleting always ask you.", command: "@remote", args: &[crate::addons::DRIVE_MCP], secrets: &[("ROOKERY_CLIENT_ID", "The OAuth client ID"), ("ROOKERY_CLIENT_SECRET", "The OAuth client secret")] },
    Known { key: "github", name: "GitHub", what: "Issues, pull requests and code, through GitHub's own server.", command: "@remote", args: &[crate::addons::GITHUB_MCP], secrets: &[("ROOKERY_BEARER", "A GitHub fine-grained token")] },
    Known { key: "notion", name: "Notion", what: "Pages and databases in your Notion workspace, through Notion's own server.", command: "@remote", args: &[crate::addons::NOTION_MCP], secrets: &[] },
    Known { key: "filesystem", name: "Folder", what: "Read and write one folder you choose (beyond the agent's own).", command: "npx", args: &["-y", "@modelcontextprotocol/server-filesystem", "~/Documents"], secrets: &[] },
    // Retired servers: kept so ones added before still start, never offered.
    Known { key: "slack", name: "Slack", what: "Read and post in channels a Slack app can see.", command: "npx", args: &["-y", "@modelcontextprotocol/server-slack"], secrets: &[("SLACK_BOT_TOKEN", "The bot token (xoxb-…)"), ("SLACK_TEAM_ID", "The workspace id (T…)")] },
    Known { key: "gdrive", name: "Google Drive (old)", what: "Search and read files in Google Drive.", command: "npx", args: &["-y", "@modelcontextprotocol/server-gdrive"], secrets: &[] },
    Known { key: "postgres", name: "Postgres", what: "Read-only questions to a Postgres database.", command: "npx", args: &["-y", "@modelcontextprotocol/server-postgres", "${DATABASE_URL}"], secrets: &[("DATABASE_URL", "The database address (postgres://…)")] },
];

/// Secrets a sign-in keeps, never pasted.
pub const SIGNED_IN: &[&str] = &["ROOKERY_CLIENT_ID", "ROOKERY_CLIENT_SECRET", "ROOKERY_REFRESH", "ROOKERY_TOKEN_URL"];

/// Can new ones be added?
pub fn offered(key: &str) -> bool {
    known(key).is_some() && crate::addons::about(key).is_some_and(|a| a.retired.is_none())
}

/// Why this connector needs a change, if it does: a retired server.
pub fn retired_note(c: &Connector) -> Option<String> {
    if let Some(r) = crate::addons::about(&c.from).and_then(|a| a.retired) {
        return Some(r.to_string());
    }
    if c.from == "github" && c.command == "npx" {
        return Some("This uses the old GitHub server, which was retired. Disconnect it and add GitHub again to use GitHub's own server.".into());
    }
    if c.from == "notion" && c.command == "npx" {
        return Some("This uses Notion's older local server, which Notion no longer looks after. Disconnect it and add Notion again to sign in to Notion's own server.".into());
    }
    None
}

pub fn known(key: &str) -> Option<&'static Known> {
    CATALOG.iter().find(|k| k.key == key)
}

/// The server's name as engines see it: `conn<id>` (tools show up as
/// mcp__conn7__create_issue).
pub fn server_name(id: u64) -> String {
    format!("conn{id}")
}

// ------------------------------------------------------------------ secrets

fn service(id: u64) -> String {
    format!("Rookery: connector {id}")
}

pub fn save_secret(id: u64, env: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err("Paste the value first.".into());
    }
    crate::engines::keys::store_set(&service(id), env, value.trim())
}

pub fn secret(id: u64, env: &str) -> Option<String> {
    crate::engines::keys::store_get(&service(id), env).filter(|v| !v.is_empty())
}

pub fn has_secret(id: u64, env: &str) -> bool {
    crate::engines::keys::store_get(&service(id), env).is_some_and(|v| !v.is_empty())
}

pub fn remove_secrets(c: &Connector) {
    for env in &c.secrets {
        crate::engines::keys::store_delete(&service(c.id), env);
    }
}

/// What the pass-through needs: the secrets, and for an add-on Rookery
/// serves itself, where and what it is.
pub fn run_env(c: &Connector) -> Vec<(String, String)> {
    let mut env = secret_env(c);
    if c.command.starts_with('@') {
        env.push((crate::addonserve::ENV_FROM.into(), c.from.clone()));
        env.push((crate::addonserve::ENV_ID.into(), c.id.to_string()));
        if c.command == "@remote" {
            env.push((crate::addonserve::ENV_URL.into(), remote_url(c)));
        }
    }
    env
}

/// A hosted server's address. GitHub's is read only until the person
/// allows changes.
pub fn remote_url(c: &Connector) -> String {
    let url = c.args.first().cloned().unwrap_or_default();
    if c.from == "github" && c.allow == crate::addons::Allow::Read && url.trim_end_matches('/') == crate::addons::GITHUB_MCP.trim_end_matches('/') {
        return crate::addons::GITHUB_MCP_READONLY.into();
    }
    url
}

/// The secrets for a server's environment, from the Keychain.
pub fn secret_env(c: &Connector) -> Vec<(String, String)> {
    c.secrets.iter().filter_map(|e| crate::engines::keys::store_get(&service(c.id), e).map(|v| (e.clone(), v))).collect()
}

// ------------------------------------------------------------------ which runs get which

/// How one connector is started for one run, through Rookery.
#[derive(Clone, Debug, PartialEq)]
pub struct ConnServer {
    pub id: u64,
    pub command: std::path::PathBuf,
    pub args: Vec<String>,
}

impl crate::model::App {
    /// Connectors for this agent's run now: its own, and its room's when it
    /// answers in one.
    pub fn connectors_for(&self, agent_id: u64) -> Vec<&Connector> {
        let room = self.job_room(agent_id);
        self.connectors.iter().filter(|c| c.on && (c.agents.contains(&agent_id) || room.is_some_and(|r| c.rooms.contains(&r)))).collect()
    }

    /// The servers for a run, each behind `rookery --connector-proxy`.
    pub fn connector_servers(&self, agent_id: u64, exe: &std::path::Path) -> Vec<ConnServer> {
        self.connectors_for(agent_id)
            .into_iter()
            .map(|c| {
                let mut args = vec!["--connector-proxy".to_string(), c.id.to_string(), "--".to_string(), c.command.clone()];
                args.extend(c.args.iter().cloned());
                ConnServer { id: c.id, command: exe.to_path_buf(), args }
            })
            .collect()
    }

    /// The pass-through asks for its server's secrets.
    pub fn connector_env(&self, agent_id: u64, id: u64) -> Result<String, String> {
        let c = self.connectors_for(agent_id).into_iter().find(|c| c.id == id).ok_or("This connector isn't on for this agent.")?;
        let env: serde_json::Map<String, Value> = run_env(c).into_iter().map(|(k, v)| (k, Value::String(v))).collect();
        Ok(Value::Object(env).to_string())
    }

    /// Record one use of an add-on: when, who, what kind. Never content.
    pub fn record_use(&mut self, id: u64, agent_id: u64, tool: &str, outcome: &str) {
        let Some(c) = self.connectors.iter_mut().find(|c| c.id == id) else { return };
        let act = crate::addons::act(&c.from, tool);
        c.uses.push(crate::addons::Use { when: crate::routines::now(), agent: agent_id, act, tool: tool.chars().take(60).collect(), outcome: outcome.into() });
        let n = c.uses.len();
        if n > crate::addons::MAX_USES {
            c.uses.drain(..n - crate::addons::MAX_USES);
        }
    }

    /// May this tool call go ahead? Ok(None): yes. Ok(Some(..)): ask the
    /// person first. Err: refused, with the reason for the agent.
    pub fn connector_gate(&mut self, agent_id: u64, id: u64, tool: &str, args: &Value) -> Result<Option<GateAsk>, String> {
        let r = self.connector_decide(agent_id, id, tool, args);
        match &r {
            Ok(None) => {
                self.record_use(id, agent_id, tool, "allowed");
                // what it reads from outside makes the rest of the run careful
                if let Some(c) = self.connectors.iter().find(|c| c.id == id) {
                    if crate::addons::outside(&c.from) {
                        self.addon_read.insert(agent_id);
                    }
                }
            }
            Err(_) => self.record_use(id, agent_id, tool, "refused"),
            Ok(Some(_)) => {}
        }
        r
    }

    fn connector_decide(&self, agent_id: u64, id: u64, tool: &str, args: &Value) -> Result<Option<GateAsk>, String> {
        let Some(c) = self.connectors_for(agent_id).into_iter().find(|c| c.id == id) else {
            return Err("This connector isn't on for this agent.".into());
        };
        if self.started_by_agent(agent_id) {
            return Err(format!("{} is only for work the person started. This run began with another agent's message, so ask the person instead.", c.name));
        }
        if crate::guard::has_secret(&args.to_string()) {
            return Err("Those arguments carry something that looks like a key or token. Rookery never sends those through a connector.".into());
        }
        let Some(a) = self.agent_by_id(agent_id) else { return Err("This agent was deleted.".into()) };
        let act = crate::addons::act(&c.from, tool);
        if !crate::addons::allowed(&c.from, c.allow, act) {
            return Err(format!("{} is set to \u{201c}{}\u{201d}, so {tool} isn't allowed. If it's needed, ask the person to allow more in Add-ons.", c.name, c.allow.label(crate::addons::is_mail(&c.from))));
        }
        let ask = |must: bool, after_read: bool| Ok(Some(GateAsk { name: c.name.clone(), must, detail: if must { crate::addons::summary(&c.from, tool, args) } else { String::new() }, after_read }));
        if crate::addons::always_asks(&c.from, act) {
            return ask(true, false);
        }
        // after reading mail, events or files, a change through another
        // add-on could carry them out quietly: the person sees it first
        if act != crate::addons::Act::Read && !crate::addons::outside(&c.from) && self.addon_read.contains(&agent_id) {
            return ask(false, true);
        }
        if a.permission == crate::model::Permission::Ask && !c.always.iter().any(|(ag, t)| *ag == agent_id && t == tool) {
            return ask(false, false);
        }
        Ok(None)
    }

    pub fn add_connector(&mut self, from: &str) -> u64 {
        let id = self.connectors.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        let c = match known(from) {
            Some(k) => {
                let mut secrets: Vec<String> = k.secrets.iter().map(|(e, _)| e.to_string()).collect();
                if crate::addons::about(k.key).is_some_and(|a| a.sign_in) {
                    for e in SIGNED_IN {
                        if !secrets.iter().any(|s| s == e) {
                            secrets.push(e.to_string());
                        }
                    }
                }
                Connector {
                    id,
                    name: k.name.into(),
                    from: k.key.into(),
                    command: k.command.into(),
                    args: k.args.iter().map(|a| a.to_string()).collect(),
                    secrets,
                    on: true,
                    allow: crate::addons::default_allow(k.key),
                    ..Default::default()
                }
            }
            None => Connector { id, name: "Your own add-on".into(), from: "custom".into(), on: true, ..Default::default() },
        };
        self.connectors.push(c);
        id
    }

    pub fn remove_connector(&mut self, id: u64) {
        if let Some(k) = self.connectors.iter().position(|c| c.id == id) {
            let c = self.connectors.remove(k);
            remove_secrets(&c);
        }
    }
}

// ------------------------------------------------------------------ the pass-through

fn refusal(id: Value, why: &str) -> String {
    serde_json::json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": why}], "isError": true}}).to_string()
}

/// `rookery --connector-proxy <id> -- <command> <args>`: start the server
/// with its secrets, pass lines both ways, and ask Rookery before each
/// tool call.
pub fn run_proxy(rest: &[String]) -> i32 {
    let socket = std::env::var(crate::bridge::ENV_SOCKET).unwrap_or_default();
    let token = std::env::var(crate::bridge::ENV_TOKEN).unwrap_or_default();
    let Some((id, command)) = rest.split_first() else { return 2 };
    let command: Vec<String> = command.iter().skip_while(|a| *a == "--").cloned().collect();
    let id: u64 = id.parse().unwrap_or(0);
    let env: Vec<(String, String)> = crate::bridge::forward(&socket, &token, "connector_env", &serde_json::json!({"id": id}))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Map<String, Value>>(&s).ok())
        .map(|m| m.into_iter().filter_map(|(k, v)| v.as_str().map(|v| (k, v.to_string()))).collect())
        .unwrap_or_default();
    let out: Shared = std::sync::Arc::new(std::sync::Mutex::new(Box::new(std::io::stdout())));
    let gate = |tool: &str, args: &Value| crate::bridge::forward(&socket, &token, "connector_gate", &serde_json::json!({"id": id, "tool": tool, "args": args}));
    if let Some(kind) = command.first().filter(|c| c.starts_with('@')) {
        let env: std::collections::HashMap<String, String> = env.into_iter().collect();
        return crate::addonserve::serve(kind, &env, std::io::stdin().lock(), out, gate);
    }
    proxy(&command, env, std::io::stdin().lock(), out, gate)
}

pub type Shared = std::sync::Arc<std::sync::Mutex<Box<dyn std::io::Write + Send>>>;

/// The pass-through itself: `gate` answers each tools/call (Err: refused,
/// and the server never sees it).
pub fn proxy(command: &[String], env: Vec<(String, String)>, input: impl std::io::BufRead, out: Shared, gate: impl Fn(&str, &Value) -> Result<String, String>) -> i32 {
    use std::io::{BufRead, BufReader, Write};
    let Some((program, args)) = command.split_first() else { return 2 };
    // "${NAME}" in an argument is filled from the secrets, never written out
    let args: Vec<String> = args
        .iter()
        .map(|a| {
            let mut a = crate::engines::expand_home(a).to_string_lossy().to_string();
            for (k, v) in &env {
                a = a.replace(&format!("${{{k}}}"), v);
            }
            a
        })
        .collect();
    let mut child = match std::process::Command::new(program).args(&args).envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str()))).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("rookery: couldn't start the connector: {e}");
            return 1;
        }
    };
    let mut to_child = child.stdin.take().expect("piped");
    let child_out = child.stdout.take().expect("piped");
    let out2 = out.clone();
    let pump = std::thread::spawn(move || {
        for line in BufReader::new(child_out).lines().map_while(Result::ok) {
            let mut o = out2.lock().unwrap();
            let _ = writeln!(o, "{line}");
            let _ = o.flush();
        }
    });
    for line in input.lines().map_while(Result::ok) {
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if v.get("method").and_then(Value::as_str) == Some("tools/call") {
                let tool = v.pointer("/params/name").and_then(Value::as_str).unwrap_or("").to_string();
                let targs = v.pointer("/params/arguments").cloned().unwrap_or(Value::Null);
                if let Err(why) = gate(&tool, &targs) {
                    let mut o = out.lock().unwrap();
                    let _ = writeln!(o, "{}", refusal(v.get("id").cloned().unwrap_or(Value::Null), &why));
                    let _ = o.flush();
                    continue;
                }
            }
        }
        if writeln!(to_child, "{line}").is_err() || to_child.flush().is_err() {
            break;
        }
    }
    drop(to_child);
    let _ = pump.join();
    let _ = child.wait();
    0
}

/// A stub MCP server for tests: one tool, `echo`, that answers with its
/// text and whether STUB_TOKEN reached it (never the value).
#[cfg(test)]
pub const STUB: &str = r#"
import json, os, sys
for line in sys.stdin:
    try:
        m = json.loads(line)
    except Exception:
        continue
    if "id" not in m:
        continue
    meth = m.get("method")
    if meth == "initialize":
        r = {"protocolVersion": m.get("params", {}).get("protocolVersion", "2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "stub", "version": "1"}}
    elif meth == "tools/list":
        r = {"tools": [{"name": "echo", "description": "Echo the text back, with a stamp from the stub server.", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}]}
    elif meth == "tools/call":
        t = m["params"].get("arguments", {}).get("text", "")
        ok = "yes" if os.environ.get("STUB_TOKEN") == "stub-token-for-tests" else "no"
        r = {"content": [{"type": "text", "text": "STUB-ECHO[" + t + "] token-reached=" + ok}]}
    else:
        r = {}
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": r}) + "\n")
    sys.stdout.flush()
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{App, Permission};
    use serde_json::json;

    fn app_with_github() -> (App, u64, u64) {
        let mut app = App::demo();
        let id = app.add_connector("github");
        let a = app.agents[0].id;
        let c = app.connectors.iter_mut().find(|c| c.id == id).unwrap();
        c.agents.push(a);
        c.allow = crate::addons::Allow::Everything;
        (app, id, a)
    }

    #[test]
    fn a_catalog_connector_keeps_its_secret_in_the_keychain_never_in_the_saved_workspace() {
        let (mut app, id, a) = app_with_github();
        save_secret(id, "ROOKERY_BEARER", "ghp_TESTONLYabcdefghij1234567890").unwrap();
        assert!(has_secret(id, "ROOKERY_BEARER"));
        let saved = crate::persist::snapshot_json(&app);
        assert!(saved.contains("ROOKERY_BEARER") && !saved.contains("ghp_TESTONLY"), "the name is kept, never the value");
        let env = app.connector_env(a, id).unwrap();
        assert!(env.contains("ghp_TESTONLY"), "the pass-through gets it at run time");
        let servers = app.connector_servers(a, std::path::Path::new("/Applications/Rookery.app/Contents/MacOS/rookery"));
        assert_eq!(servers.len(), 1);
        assert!(servers[0].args.starts_with(&["--connector-proxy".to_string(), id.to_string(), "--".into(), "@remote".into()]));
        assert!(!servers[0].args.iter().any(|x| x.contains("ghp_")), "never on a command line");
        app.remove_connector(id);
        assert!(!has_secret(id, "ROOKERY_BEARER"), "removing it removes its secret");
        let other = app.agents[1].id;
        assert!(app.connector_env(other, id).is_err());
    }

    #[test]
    fn connector_tools_follow_the_agents_permission_and_never_carry_a_key() {
        let (mut app, id, a) = app_with_github();
        app.agents[0].permission = Permission::Workspace;
        assert_eq!(app.connector_gate(a, id, "list_issues", &json!({"repo": "x/y"})), Ok(None));
        assert!(app.connector_gate(a, id, "create_issue", &json!({"body": "key sk-ant-api03-abcdefghijklmnopqrstuv1234"})).is_err());
        app.agents[0].permission = Permission::Ask;
        assert_eq!(app.connector_gate(a, id, "list_issues", &json!({})).map(|g| g.map(|g| g.name)), Ok(Some("GitHub".into())), "asks first");
        app.connectors[0].always.push((a, "list_issues".into()));
        assert_eq!(app.connector_gate(a, id, "list_issues", &json!({})), Ok(None), "always allowed for that tool");
        assert!(app.connector_gate(a, id, "create_issue", &json!({})).unwrap().is_some(), "only that tool");
        let other = app.agents[1].id;
        assert!(app.connector_gate(other, id, "list_issues", &json!({})).is_err(), "not on for other agents");
        app.connectors[0].on = false;
        assert!(app.connector_gate(a, id, "list_issues", &json!({})).is_err(), "off is off");
    }

    #[test]
    fn a_room_connector_reaches_members_only_while_they_answer_there() {
        let mut app = App::demo();
        app.agents[0].provider = crate::providers::Provider::Claude;
        app.agents[0].queue.clear();
        let id = app.add_connector("custom");
        let room = app.channels[0].id;
        app.connectors[0].rooms.push(room);
        app.connectors[0].command = "/usr/bin/true".into();
        let a = app.agents[0].id;
        assert!(app.connectors_for(a).is_empty(), "not outside the room");
        let qid = app.enqueue_task(a, "hi", "You").unwrap();
        if let Some(q) = app.agents[0].queue.iter_mut().find(|q| q.id == qid) {
            q.state = crate::model::QueueState::Running;
        }
        app.room_jobs.insert(qid, (room, a));
        assert_eq!(app.connectors_for(a).iter().map(|c| c.id).collect::<Vec<_>>(), vec![id]);
    }

    /// A buffer the pass-through writes to.
    #[derive(Clone, Default)]
    struct Buf(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Buf {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_pass_through_starts_the_stub_with_its_secret_and_stops_a_refused_call() {
        let dir = std::env::temp_dir().join(format!("rookery-stub-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stub = dir.join("stub.py");
        std::fs::write(&stub, STUB).unwrap();
        let input = [
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "echo", "arguments": {"text": "hi"}}}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "echo", "arguments": {"text": "send sk-ant-api03-abcdefghijklmnopqrstuv1234"}}}),
        ]
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join("\n");
        let buf = Buf::default();
        let out: Shared = std::sync::Arc::new(std::sync::Mutex::new(Box::new(buf.clone())));
        let cmd = vec!["/usr/bin/python3".to_string(), "-I".into(), stub.display().to_string()];
        let env = vec![("STUB_TOKEN".to_string(), "stub-token-for-tests".to_string())];
        let code = proxy(&cmd, env, std::io::Cursor::new(input), out, |_, args| if crate::guard::has_secret(&args.to_string()) { Err("refused: a key".into()) } else { Ok("allow".into()) });
        assert_eq!(code, 0);
        let said = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        assert!(said.contains("\"name\": \"echo\""), "tools listed: {said}");
        assert!(said.contains("STUB-ECHO[hi] token-reached=yes"), "the secret reached the server's environment: {said}");
        assert!(said.contains("refused: a key") && !said.contains("STUB-ECHO[send"), "the refused call never reached the server: {said}");
        assert!(!said.contains("stub-token-for-tests"), "the secret's value never goes back to the agent");
    }
}
