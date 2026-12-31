// Rookery — the tool bridge.
//
// Claude Code and Codex can use tools from an MCP server: a program they start
// that speaks JSON-RPC on stdin and stdout. Rookery is that program too: run
// as `rookery --mcp-bridge`, it lists Rookery's tools and forwards each call
// over a local socket to the open Rookery window, which does the work (send a
// message to another agent, remember a fact) and answers.
//
// Each agent gets its own secret token, so a call always says truly which
// agent made it. The socket lives in a folder only this user can open.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use serde_json::{json, Value};

pub const SERVER_NAME: &str = "rookery";
pub const ENV_SOCKET: &str = "ROOKERY_BRIDGE";
pub const ENV_TOKEN: &str = "ROOKERY_AGENT_TOKEN";
/// Set for a run that reads files through Rookery (see project_read.rs).
pub const ENV_FILES: &str = "ROOKERY_FILES";
/// How long a tool call may wait for the app.
const CALL_TIMEOUT: Duration = Duration::from_secs(60);
/// How long the person has to sign in for an agent.
pub const SIGN_IN_WAIT: Duration = Duration::from_secs(15 * 60);
/// How long an "Ask first" agent's visit to a new site waits for the person.
pub const GATE_WAIT: Duration = Duration::from_secs(10 * 60);

/// Calls the browser pass-through makes, never the agent.
pub const INTERNAL_TOOLS: &[&str] = &["browser_gate", "browser_page", "browser_human_check", "connector_gate", "connector_env", "connector_refresh"];

/// How long one call may wait, a little past the app's own deadline.
pub fn call_timeout(tool: &str) -> Duration {
    match tool {
        "ask_person_to_sign_in" | "browser_human_check" => SIGN_IN_WAIT + Duration::from_secs(30),
        "browser_gate" | "connector_gate" => GATE_WAIT + Duration::from_secs(30),
        _ => CALL_TIMEOUT,
    }
}

/// What an engine needs to start the bridge for one agent.
#[derive(Clone, Debug)]
pub struct ToolBridge {
    pub exe: PathBuf,
    pub socket: PathBuf,
    pub token: String,
    /// The agent's own web browser, when it has one.
    pub browser: Option<crate::engines::browser::BrowserServer>,
    /// Connectors on for this run, each behind Rookery's pass-through.
    pub connectors: Vec<crate::connectors::ConnServer>,
    /// Also the tools that list, read and search files.
    pub files: bool,
}

impl ToolBridge {
    /// The `--mcp-config` JSON for Claude Code.
    pub fn claude_config(&self) -> String {
        let mut servers = json!({
            SERVER_NAME: {
                "type": "stdio",
                "command": self.exe.display().to_string(),
                "args": ["--mcp-bridge"],
                "env": { ENV_SOCKET: self.socket.display().to_string(), ENV_TOKEN: self.token }
            }
        });
        if let Some(b) = &self.browser {
            // The pass-through in front of the browser asks Rookery over
            // the same socket, as this agent.
            servers[crate::engines::browser::SERVER_NAME] = json!({
                "type": "stdio",
                "command": b.command.display().to_string(),
                "args": b.args,
                "env": { ENV_SOCKET: self.socket.display().to_string(), ENV_TOKEN: self.token }
            });
        }
        for c in &self.connectors {
            servers[crate::connectors::server_name(c.id)] = json!({
                "type": "stdio",
                "command": c.command.display().to_string(),
                "args": c.args,
                "env": { ENV_SOCKET: self.socket.display().to_string(), ENV_TOKEN: self.token }
            });
        }
        json!({ "mcpServers": servers }).to_string()
    }

    /// The Claude permission rules that allow these servers' tools.
    pub fn claude_rules(&self) -> Vec<String> {
        let mut r = vec![format!("mcp__{SERVER_NAME}")];
        if self.browser.is_some() {
            r.push(format!("mcp__{}", crate::engines::browser::SERVER_NAME));
        }
        // Rookery's pass-through asks the person; Claude doesn't ask again
        for c in &self.connectors {
            r.push(format!("mcp__{}", crate::connectors::server_name(c.id)));
        }
        r
    }

    /// The `-c` overrides that give Codex the same server.
    pub fn codex_overrides(&self) -> Vec<String> {
        let q = |s: &str| serde_json::to_string(s).unwrap_or_default(); // a TOML basic string
        let mut o = vec![
            format!("mcp_servers.{SERVER_NAME}.command={}", q(&self.exe.display().to_string())),
            format!("mcp_servers.{SERVER_NAME}.args=[\"--mcp-bridge\"]"),
            format!(
                "mcp_servers.{SERVER_NAME}.env={{{ENV_SOCKET}={},{ENV_TOKEN}={}{}}}",
                q(&self.socket.display().to_string()),
                q(&self.token),
                if self.files { format!(",{ENV_FILES}=\"1\"") } else { String::new() }
            ),
            // Rookery's own tools never need a prompt that nobody can answer.
            format!("mcp_servers.{SERVER_NAME}.default_tools_approval_mode=\"approve\""),
            // Asking the person to sign in waits for them, up to 15 minutes.
            format!("mcp_servers.{SERVER_NAME}.tool_timeout_sec={}", call_timeout("ask_person_to_sign_in").as_secs()),
        ];
        if let Some(b) = &self.browser {
            let n = crate::engines::browser::SERVER_NAME;
            let args: Vec<String> = b.args.iter().map(|a| q(a)).collect();
            o.push(format!("mcp_servers.{n}.command={}", q(&b.command.display().to_string())));
            o.push(format!("mcp_servers.{n}.args=[{}]", args.join(",")));
            o.push(format!("mcp_servers.{n}.env={{{ENV_SOCKET}={},{ENV_TOKEN}={}}}", q(&self.socket.display().to_string()), q(&self.token)));
            // The first start downloads the server, which can take a while.
            o.push(format!("mcp_servers.{n}.startup_timeout_sec=90"));
            // Codex can't show a prompt here, so its own approval is off; at
            // "Ask first" Rookery's pass-through asks the person instead.
            o.push(format!("mcp_servers.{n}.default_tools_approval_mode=\"approve\""));
            o.push(format!("mcp_servers.{n}.tool_timeout_sec={}", call_timeout("browser_gate").as_secs()));
        }
        for c in &self.connectors {
            let n = crate::connectors::server_name(c.id);
            let args: Vec<String> = c.args.iter().map(|a| q(a)).collect();
            o.push(format!("mcp_servers.{n}.command={}", q(&c.command.display().to_string())));
            o.push(format!("mcp_servers.{n}.args=[{}]", args.join(",")));
            o.push(format!("mcp_servers.{n}.env={{{ENV_SOCKET}={},{ENV_TOKEN}={}}}", q(&self.socket.display().to_string()), q(&self.token)));
            o.push(format!("mcp_servers.{n}.startup_timeout_sec=90"));
            o.push(format!("mcp_servers.{n}.default_tools_approval_mode=\"approve\""));
            o.push(format!("mcp_servers.{n}.tool_timeout_sec={}", call_timeout("connector_gate").as_secs()));
        }
        o
    }
}

/// A random token: 16 bytes from the system, as hex.
pub fn new_token() -> String {
    // from the system's own random source; it can't fail (reading
    // /dev/urandom could, and left an all-zero token when it did)
    let mut b = [0u8; 16];
    unsafe { libc::arc4random_buf(b.as_mut_ptr().cast(), b.len()) };
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// ------------------------------------------------------------------ the tools

pub fn tool_list() -> Value {
    let mut tools = json!([
        {
            "name": "list_agents",
            "description": "List the other agents in Rookery that you can message: name, handle, what they do, whether they're busy, when they were last active, and whose answers each is waiting for.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "message_agent",
            "description": "Send a message to one or more other Rookery agents (up to 8), for example to hand over part of a task or ask a question. With expects_reply true (the default), all their answers come back to you together as one new message once every one is done, so after sending, finish your turn instead of waiting. Use expects_reply false for status updates, FYIs and reports back to whoever gave you the task: they still read it, but nothing comes back. Never send thanks or acknowledgements.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "to": {"type": "array", "items": {"type": "string"}, "maxItems": 8, "description": "Each agent's name or @handle"},
                    "message": {"type": "string", "description": "What to say; include everything they need, they can't see your conversation"},
                    "expects_reply": {"type": "boolean", "description": "false for information: nothing comes back. Default true"},
                    "files": {"type": "array", "items": {"type": "string"}, "maxItems": 10, "description": "Up to 10 files in your folder (paths relative to it, or absolute) to copy into each recipient's folder, under rookery-inbox/"}
                },
                "required": ["to", "message"]
            }
        },
        {
            "name": "stop_my_request",
            "description": "Take back a message you sent to one agent that they haven't finished: it leaves their queue (or stops, if they're on it) and they're told.",
            "inputSchema": {
                "type": "object",
                "properties": {"to": {"type": "string", "description": "The agent's name or @handle"}},
                "required": ["to"]
            }
        },
        {
            "name": "reply_to_member",
            "description": "Inside a room only: a short reply (under 1000 characters) to another member about the person's current message there. It shows in the room; nothing comes back. At most 2 per message from the person.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "to": {"type": "string", "description": "The member's name or @handle"},
                    "message": {"type": "string"}
                },
                "required": ["to", "message"]
            }
        },
        {
            "name": "remember",
            "description": "Save a fact to your long-term memory, so you know it in later conversations. One short, self-contained fact per call. To correct a fact you already have, pass its id with the new text instead of adding a near-duplicate. pinned true keeps it always in mind (space is small); otherwise it's found with recall. Never save keys, tokens or passwords.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "fact": {"type": "string", "description": "The fact, or the corrected text when id is given"},
                    "id": {"type": "integer", "description": "Update this fact in place instead of adding one"},
                    "pinned": {"type": "boolean", "description": "Pin (true) or unpin (false)"}
                }
            }
        },
        {
            "name": "recall",
            "description": "Search your long-term memory with a few words; the best matches come first. Leave query empty to list everything you remember.",
            "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}}}
        },
        {
            "name": "ask_person_to_sign_in",
            "description": "Only with your own browser: when a page needs the person to sign in (a login form, a two-factor code, a captcha), ask them to do it in your browser window. It waits until they say they're done or skip, up to 15 minutes, and answers \"signed in\", \"skipped\" or \"timed out\". Never ask for passwords or codes in chat.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "site": {"type": "string", "description": "The site to sign in to, like github.com"},
                    "why": {"type": "string", "description": "What you need the sign-in for, in one short sentence"}
                },
                "required": ["site"]
            }
        },
        {
            "name": "find_skill",
            "description": "Search every skill on this Mac (the person's own, their plugins' and the Library's) with a few words about what you need. Returns up to five, best first: name, what it's for, where it comes from. Then load one with use_skill.",
            "inputSchema": {
                "type": "object",
                "properties": {"query": {"type": "string", "description": "A few words about the task, like \"merge pdf files\""}},
                "required": ["query"]
            }
        },
        {
            "name": "use_skill",
            "description": "Load one skill by its name (from find_skill or a suggestion): its full instructions, and the folder its other files are in. Load a skill only when the task needs it.",
            "inputSchema": {
                "type": "object",
                "properties": {"name": {"type": "string"}},
                "required": ["name"]
            }
        },
        {
            "name": "share_file",
            "description": "Share a file from your folder with the person: in the room you are answering in (everyone there sees it), else in your chat. Up to 25 MB, from inside your folder only.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "The file, relative to your folder (or an absolute path inside it)"},
                    "note": {"type": "string", "description": "A line about what it is (optional)"}
                },
                "required": ["path"]
            }
        },
        {
            "name": "forget",
            "description": "Remove a fact from your memory by its number from recall.",
            "inputSchema": {
                "type": "object",
                "properties": {"id": {"type": "integer"}},
                "required": ["id"]
            }
        }
    ]);
    if let Some(list) = tools.as_array_mut() {
        list.extend(crate::board::tools());
        list.extend(crate::table::tools());
        list.extend(crate::pages::tools());
        list.push(crate::showme::tool());
    }
    tools
}

// ------------------------------------------------------------------ app side

/// One tool call waiting for the app to answer.
pub struct Call {
    pub token: String,
    pub tool: String,
    pub args: Value,
    reply: Sender<Result<String, String>>,
}

impl Call {
    pub fn answer(self, r: Result<String, String>) {
        let _ = self.reply.send(r);
    }

    /// A call as if it came over the socket, and where its answer goes.
    #[cfg(test)]
    pub fn test(tool: &str, args: Value) -> (Call, Receiver<Result<String, String>>) {
        let (reply, rx) = channel();
        (Call { token: String::new(), tool: tool.into(), args, reply }, rx)
    }
}

pub struct Bridge {
    pub socket: PathBuf,
    rx: Receiver<Call>,
}

impl Bridge {
    /// Listen on a fresh socket in a private folder.
    pub fn start() -> Result<Bridge, String> {
        let dir = std::env::temp_dir().join(format!("rookery-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        // tests start many apps in one process: each gets its own socket, or
        // one test's start removed the socket another was listening on
        let socket = if cfg!(test) {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            dir.join(format!("bridge-{}.sock", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)))
        } else {
            dir.join("bridge.sock")
        };
        let _ = std::fs::remove_file(&socket);
        Bridge::start_at(&socket)
    }

    pub fn start_at(socket: &Path) -> Result<Bridge, String> {
        let listener = UnixListener::bind(socket).map_err(|e| format!("couldn't open the tool bridge: {e}"))?;
        let (tx, rx) = channel::<Call>();
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let tx = tx.clone();
                std::thread::spawn(move || serve(conn, tx));
            }
        });
        Ok(Bridge { socket: socket.to_path_buf(), rx })
    }

    pub fn drain(&self) -> Vec<Call> {
        self.rx.try_iter().collect()
    }
}

/// One connection: one request line, one answer line.
fn serve(conn: UnixStream, tx: Sender<Call>) {
    let _ = conn.set_read_timeout(Some(Duration::from_secs(10)));
    let mut line = String::new();
    let mut reader = BufReader::new(match conn.try_clone() {
        Ok(c) => c,
        Err(_) => return,
    });
    if reader.read_line(&mut line).is_err() || line.len() > 1_000_000 {
        return;
    }
    let req: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
    let (rtx, rrx) = channel();
    let tool = req.get("tool").and_then(Value::as_str).unwrap_or("").to_string();
    let call = Call {
        token: req.get("token").and_then(Value::as_str).unwrap_or("").to_string(),
        tool: req.get("tool").and_then(Value::as_str).unwrap_or("").to_string(),
        args: req.get("args").cloned().unwrap_or(json!({})),
        reply: rtx,
    };
    let answer = if tx.send(call).is_err() {
        Err("Rookery is closing.".to_string())
    } else {
        rrx.recv_timeout(call_timeout(&tool)).unwrap_or_else(|_| Err("Rookery didn't answer in time.".into()))
    };
    let out = match answer {
        Ok(t) => json!({"ok": t}),
        Err(e) => json!({"error": e}),
    };
    let mut w = conn;
    let _ = writeln!(w, "{out}");
}

// ------------------------------------------------------------------ the MCP server

/// `rookery --mcp-bridge`: an MCP server on stdin and stdout.
pub fn run_mcp_server() {
    let socket = std::env::var(ENV_SOCKET).unwrap_or_default();
    let token = std::env::var(ENV_TOKEN).unwrap_or_default();
    let files = std::env::var(ENV_FILES).is_ok();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        // Only Rookery's listed tools: the browser pass-through's own calls
        // can't be made from here.
        if let Some(resp) = handle_rpc_with(&line, files, |tool, args| {
            if INTERNAL_TOOLS.contains(&tool) {
                return Err(format!("There's no tool called {tool}."));
            }
            forward(&socket, &token, tool, args)
        }) {
            let _ = writeln!(out, "{resp}");
            let _ = out.flush();
        }
    }
}

/// Answer one JSON-RPC message. Notifications (no id) get no answer.
#[cfg(test)]
pub fn handle_rpc(line: &str, call: impl Fn(&str, &Value) -> Result<String, String>) -> Option<Value> {
    handle_rpc_with(line, false, call)
}

/// The same, with the tools for files in the list when `files` is on.
pub fn handle_rpc_with(line: &str, files: bool, call: impl Fn(&str, &Value) -> Result<String, String>) -> Option<Value> {
    let msg: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}})),
    };
    let id = msg.get("id").cloned()?;
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let result = match method {
        "initialize" => {
            let version = msg
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18")
                .to_string();
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION")}
            })
        }
        "ping" => json!({}),
        "tools/list" => {
            let mut tools = tool_list();
            if let Some(list) = tools.as_array_mut().filter(|_| files) {
                list.extend(crate::project_read::tools());
            }
            json!({"tools": tools})
        }
        "tools/call" => {
            let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let args = msg.pointer("/params/arguments").cloned().unwrap_or(json!({}));
            match call(name, &args) {
                Ok(t) => json!({"content": [{"type": "text", "text": t}], "isError": false}),
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            }
        }
        _ => {
            return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method {method}")}}));
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// Send one call to the open Rookery and wait for its answer.
pub fn forward(socket: &str, token: &str, tool: &str, args: &Value) -> Result<String, String> {
    if socket.is_empty() || token.is_empty() {
        return Err("This tool only works inside Rookery.".into());
    }
    let mut s = UnixStream::connect(socket).map_err(|_| "Rookery isn't open, so this tool can't run.".to_string())?;
    let _ = s.set_read_timeout(Some(call_timeout(tool) + Duration::from_secs(5)));
    writeln!(s, "{}", json!({"token": token, "tool": tool, "args": args})).map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&line).map_err(|_| "Rookery sent an answer I can't read.".to_string())?;
    match (v.get("ok").and_then(Value::as_str), v.get("error").and_then(Value::as_str)) {
        (Some(t), _) => Ok(t.to_string()),
        (_, Some(e)) => Err(e.to_string()),
        _ => Err("Rookery sent an empty answer.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_and_never_blank() {
        let (a, b) = (new_token(), new_token());
        assert!(a.len() == 32 && a != b && a != "0".repeat(32));
    }

    #[test]
    fn the_pass_throughs_own_calls_can_never_come_from_an_agent() {
        // every tool name the browser and connector pass-throughs send
        let src = [include_str!("engines/browser.rs"), include_str!("connectors.rs")].concat();
        for part in src.split("forward(").skip(1) {
            let Some(name) = part.split('"').nth(1) else { continue };
            if name.starts_with("browser_") || name.starts_with("connector_") {
                assert!(INTERNAL_TOOLS.contains(&name), "{name} must be in INTERNAL_TOOLS");
                assert!(call_timeout(name) > CALL_TIMEOUT || !name.contains("check") && !name.contains("gate"), "{name} waits on the person: it needs their time");
            }
        }
    }

    #[test]
    fn the_mcp_server_speaks_json_rpc() {
        let init = handle_rpc(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#, |_, _| Ok(String::new())).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert!(handle_rpc(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, |_, _| Ok(String::new())).is_none());
        let list = handle_rpc(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, |_, _| Ok(String::new())).unwrap();
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"message_agent") && names.contains(&"remember"));
        let call = handle_rpc(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_agents","arguments":{}}}"#,
            |n, _| if n == "list_agents" { Ok("Quill".into()) } else { Err("no".into()) },
        )
        .unwrap();
        assert_eq!(call["result"]["content"][0]["text"], "Quill");
        let bad = handle_rpc(r#"{"jsonrpc":"2.0","id":4,"method":"nope"}"#, |_, _| Ok(String::new())).unwrap();
        assert_eq!(bad["error"]["code"], -32601);
    }

    #[test]
    fn a_call_goes_over_the_socket_to_the_app_and_back() {
        let dir = std::env::temp_dir().join(format!("rookery-bridge-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("b.sock");
        let _ = std::fs::remove_file(&sock);
        let bridge = Bridge::start_at(&sock).unwrap();
        let s = sock.display().to_string();
        let t = std::thread::spawn(move || forward(&s, "tok", "remember", &json!({"fact": "x"})));
        let mut answered = false;
        for _ in 0..200 {
            for c in bridge.drain() {
                assert_eq!(c.token, "tok");
                assert_eq!(c.tool, "remember");
                c.answer(Ok("saved".into()));
                answered = true;
            }
            if answered {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(t.join().unwrap(), Ok("saved".to_string()));
        assert!(forward("", "tok", "x", &json!({})).is_err());
    }

    #[test]
    fn engine_configs_carry_the_token_and_socket() {
        let mut b = ToolBridge { exe: "/Applications/Rookery".into(), socket: "/tmp/r/b.sock".into(), token: "abc".into(), browser: None, connectors: Vec::new(), files: false };
        let c: Value = serde_json::from_str(&b.claude_config()).unwrap();
        assert_eq!(c["mcpServers"]["rookery"]["env"]["ROOKERY_AGENT_TOKEN"], "abc");
        assert_eq!(c["mcpServers"]["rookery"]["args"][0], "--mcp-bridge");
        let o = b.codex_overrides().join("\n");
        assert!(o.contains("mcp_servers.rookery.command=\"/Applications/Rookery\""));
        assert!(o.contains("ROOKERY_AGENT_TOKEN=\"abc\""));
        assert_eq!(new_token().len(), 32);
        assert!(!o.contains("mcp_servers.browser") && c["mcpServers"].get("browser").is_none());
        assert_eq!(b.claude_rules(), vec!["mcp__rookery".to_string()]);
        // With a browser: Playwright's server, started through npx, with the agent's own profile.
        b.browser = Some(crate::engines::browser::server("/opt/homebrew/bin/npx".as_ref(), "/Users/d/Library/Application Support/openbot/browser/7".as_ref()));
        let c: Value = serde_json::from_str(&b.claude_config()).unwrap();
        assert_eq!(c["mcpServers"]["browser"]["command"], "/opt/homebrew/bin/npx");
        assert_eq!(c["mcpServers"]["browser"]["env"][ENV_TOKEN], "abc", "the pass-through reaches Rookery as this agent");
        assert!(b.codex_overrides().iter().any(|o| o.starts_with("mcp_servers.browser.env=") && o.contains("abc")));
        assert_eq!(c["mcpServers"]["browser"]["args"][1], crate::engines::browser::PACKAGE);
        assert_eq!(c["mcpServers"]["browser"]["args"][3], "/Users/d/Library/Application Support/openbot/browser/7/profile");
        assert_eq!(b.claude_rules(), vec!["mcp__rookery".to_string(), "mcp__browser".to_string()]);
        let o = b.codex_overrides().join("\n");
        assert!(o.contains("mcp_servers.browser.args=[\"-y\",\"@playwright/mcp@0.0.87\",\"--user-data-dir\",\"/Users/d/Library/Application Support/openbot/browser/7/profile\""), "{o}");
    }
}
