// Rookery — the add-ons Rookery serves itself, behind the same pass-through
// as every connector (`rookery --connector-proxy <id> -- @remote|@mail|@calendar`):
//
// - @remote: a service's own server on the web (GitHub, Notion, Google).
//   Lines from the agent go to it over HTTP; its answers come back as lines.
//   The key or sign-in stays in this process, sent in curl's config on stdin.
// - @mail: Gmail through its own mail servers, with an app password.
// - @calendar: one calendar, read through its private iCal address.
//
// Every tool call still asks Rookery first (`gate`), and what an outside
// add-on returns is quoted before the agent sees it.

use std::collections::HashMap;
use std::io::{BufRead, Write};

use serde_json::{json, Value};

use crate::connectors::Shared;
use crate::curlio::{self, Config};

pub const ENV_URL: &str = "ROOKERY_URL";
pub const ENV_FROM: &str = "ROOKERY_FROM";
pub const ENV_ID: &str = "ROOKERY_CONN";
pub const ENV_BEARER: &str = "ROOKERY_BEARER";
pub const ENV_CLIENT_ID: &str = "ROOKERY_CLIENT_ID";
pub const ENV_CLIENT_SECRET: &str = "ROOKERY_CLIENT_SECRET";
pub const ENV_REFRESH: &str = "ROOKERY_REFRESH";
pub const ENV_TOKEN_URL: &str = "ROOKERY_TOKEN_URL";
pub const ENV_MAIL_ADDRESS: &str = "ROOKERY_MAIL_ADDRESS";
pub const ENV_MAIL_PASSWORD: &str = "GMAIL_APP_PASSWORD";
pub const ENV_IMAP: &str = "ROOKERY_IMAP";
pub const ENV_SMTP: &str = "ROOKERY_SMTP";
pub const ENV_ICAL: &str = "ICAL_URL";

fn write_line(out: &Shared, line: &str) {
    let mut o = out.lock().unwrap();
    let _ = writeln!(o, "{line}");
    let _ = o.flush();
}

fn refusal(id: Value, why: &str) -> String {
    json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": why}], "isError": true}}).to_string()
}

/// Serve one built-in or hosted add-on until the agent's side closes.
pub fn serve(kind: &str, env: &HashMap<String, String>, input: impl BufRead, out: Shared, gate: impl Fn(&str, &Value) -> Result<String, String>) -> i32 {
    let from = env.get(ENV_FROM).cloned().unwrap_or_default();
    let outside = crate::addons::outside(&from);
    let mut remote = match kind {
        "@remote" => Some(Remote::new(env)),
        _ => None,
    };
    let mut tool_calls: Vec<Value> = Vec::new();
    for line in input.lines().map_while(Result::ok) {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        let id = v.get("id").cloned();
        let method = v.get("method").and_then(Value::as_str).unwrap_or("").to_string();
        if method == "tools/call" {
            let tool = v.pointer("/params/name").and_then(Value::as_str).unwrap_or("").to_string();
            let args = v.pointer("/params/arguments").cloned().unwrap_or(Value::Null);
            if let Err(why) = gate(&tool, &args) {
                write_line(&out, &refusal(id.unwrap_or(Value::Null), &why));
                continue;
            }
            if let Some(i) = &id {
                tool_calls.push(i.clone());
            }
        }
        let answers: Vec<String> = match (&mut remote, kind) {
            (Some(r), _) => r.send(&line),
            (None, "@mail") => local(&v, mail_tools(), |t, a| mail_call(env, t, a)),
            (None, "@calendar") => local(&v, calendar_tools(), |t, a| calendar_call(env, t, a)),
            _ => vec![refusal(id.clone().unwrap_or(Value::Null), "This add-on isn't known to this Rookery.")],
        };
        for a in answers {
            // a tool's answer from mail, events or files reaches the agent quoted
            let is_call = serde_json::from_str::<Value>(&a).ok().and_then(|x| x.get("id").cloned()).is_some_and(|i| tool_calls.contains(&i));
            write_line(&out, &if outside && is_call { crate::addons::fence_result(&from, &a) } else { a });
        }
    }
    0
}

// ------------------------------------------------------------------ a local MCP server

/// Answer one JSON-RPC message for a server Rookery runs itself.
fn local(v: &Value, tools: Value, call: impl Fn(&str, &Value) -> Result<String, String>) -> Vec<String> {
    let Some(id) = v.get("id").cloned() else { return Vec::new() };
    let result = match v.get("method").and_then(Value::as_str).unwrap_or("") {
        "initialize" => json!({"protocolVersion": v.pointer("/params/protocolVersion").and_then(Value::as_str).unwrap_or("2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "rookery-addon", "version": env!("CARGO_PKG_VERSION")}}),
        "tools/list" => json!({"tools": tools}),
        "ping" => json!({}),
        "tools/call" => {
            let tool = v.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let args = v.pointer("/params/arguments").cloned().unwrap_or(json!({}));
            match call(tool, &args) {
                Ok(text) => json!({"content": [{"type": "text", "text": text}]}),
                Err(why) => json!({"content": [{"type": "text", "text": why}], "isError": true}),
            }
        }
        m => return vec![json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("No method {m}")}}).to_string()],
    };
    vec![json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string()]
}

// ------------------------------------------------------------------ a hosted server

/// A service's own MCP server over Streamable HTTP.
pub struct Remote {
    url: String,
    bearer: Option<String>,
    oauth: Option<OAuth>,
    access: Option<String>,
    session: Option<String>,
    id: u64,
}

#[derive(Clone)]
pub struct OAuth {
    pub token_url: String,
    pub client_id: String,
    pub client_secret: String,
    pub refresh: String,
}

/// A fresh access token from a refresh token. Some services hand back a
/// new refresh token too (Notion does, each time).
pub fn refresh_access(o: &OAuth) -> Result<(String, Option<String>), String> {
    let mut c = Config::new(&o.token_url);
    c.set("data-urlencode", "grant_type=refresh_token");
    c.set("data-urlencode", &format!("refresh_token={}", o.refresh));
    c.set("data-urlencode", &format!("client_id={}", o.client_id));
    if !o.client_secret.is_empty() {
        c.set("data-urlencode", &format!("client_secret={}", o.client_secret));
    }
    let r = curlio::http(&mut c, 30)?;
    let v: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
    match v.get("access_token").and_then(Value::as_str) {
        Some(t) => Ok((t.to_string(), v.get("refresh_token").and_then(Value::as_str).map(String::from))),
        None => Err(match v.get("error").and_then(Value::as_str) {
            Some("invalid_grant") => "The sign-in has run out. Open Add-ons and press Sign in again (Google does this every 7 days for apps still in Testing).".into(),
            Some(e) => format!("Signing in again didn't work ({e})."),
            None => "Signing in again didn't work.".into(),
        }),
    }
}

/// Tell Rookery about a new refresh token, so the Keychain keeps it.
fn report_refresh(id: u64, refresh: &str) {
    let socket = std::env::var(crate::bridge::ENV_SOCKET).unwrap_or_default();
    let token = std::env::var(crate::bridge::ENV_TOKEN).unwrap_or_default();
    if !socket.is_empty() {
        let _ = crate::bridge::forward(&socket, &token, "connector_refresh", &json!({"id": id, "refresh": refresh}));
    }
}

impl Remote {
    pub fn new(env: &HashMap<String, String>) -> Remote {
        let g = |k: &str| env.get(k).cloned().unwrap_or_default();
        let oauth = (!g(ENV_REFRESH).is_empty()).then(|| OAuth { token_url: g(ENV_TOKEN_URL), client_id: g(ENV_CLIENT_ID), client_secret: g(ENV_CLIENT_SECRET), refresh: g(ENV_REFRESH) });
        Remote { url: g(ENV_URL), bearer: env.get(ENV_BEARER).filter(|b| !b.is_empty()).cloned(), oauth, access: None, session: None, id: g(ENV_ID).parse().unwrap_or(0) }
    }

    fn token(&mut self, fresh: bool) -> Result<Option<String>, String> {
        if let Some(b) = &self.bearer {
            return Ok(Some(b.clone()));
        }
        let Some(o) = self.oauth.clone() else { return Ok(None) };
        if self.access.is_none() || fresh {
            let (access, new_refresh) = refresh_access(&o)?;
            if let Some(r) = new_refresh.filter(|r| *r != o.refresh) {
                report_refresh(self.id, &r);
                if let Some(o) = self.oauth.as_mut() {
                    o.refresh = r;
                }
            }
            self.access = Some(access);
        }
        Ok(self.access.clone())
    }

    fn post(&mut self, line: &str, fresh: bool) -> Result<curlio::Reply, String> {
        let token = self.token(fresh)?;
        let mut c = Config::new(&self.url);
        c.set("request", "POST");
        c.header("Content-Type: application/json");
        c.header("Accept: application/json, text/event-stream");
        c.header("MCP-Protocol-Version: 2025-06-18");
        if let Some(t) = token {
            c.header(&format!("Authorization: Bearer {t}"));
        }
        if let Some(s) = &self.session {
            c.header(&format!("Mcp-Session-Id: {s}"));
        }
        c.set("data-binary", line);
        curlio::http(&mut c, 300)
    }

    /// Send one message; the lines that come back.
    pub fn send(&mut self, line: &str) -> Vec<String> {
        let id = serde_json::from_str::<Value>(line).ok().and_then(|v| v.get("id").cloned());
        let mut reply = self.post(line, false);
        if matches!(&reply, Ok(r) if r.status == 401) && self.oauth.is_some() {
            reply = self.post(line, true);
        }
        match reply {
            Ok(r) if (200..300).contains(&r.status) => {
                if let Some(s) = r.header("mcp-session-id") {
                    self.session = Some(s.to_string());
                }
                messages(&r.body)
            }
            Ok(r) => match id {
                Some(id) => vec![json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": status_words(r.status)}}).to_string()],
                None => Vec::new(),
            },
            Err(why) => match id {
                Some(id) => vec![json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": why}}).to_string()],
                None => Vec::new(),
            },
        }
    }
}

fn status_words(status: u16) -> String {
    match status {
        401 => "The service turned the key or sign-in down. Open Add-ons and check it.".into(),
        403 => "The service says this key isn't allowed to do that.".into(),
        404 => "Nothing at that address. Check the add-on's address.".into(),
        429 => "The service says too many requests: wait a little.".into(),
        s => format!("The service answered {s}."),
    }
}

/// The JSON-RPC messages in a reply: plain JSON, or a stream of `data:` lines.
pub fn messages(body: &str) -> Vec<String> {
    let t = body.trim();
    if t.is_empty() {
        return Vec::new();
    }
    if t.starts_with('{') || t.starts_with('[') {
        return match serde_json::from_str::<Value>(t) {
            Ok(Value::Array(a)) => a.into_iter().map(|v| v.to_string()).collect(),
            Ok(v) => vec![v.to_string()],
            Err(_) => Vec::new(),
        };
    }
    let mut out = Vec::new();
    let mut data = String::new();
    for l in body.lines().chain(std::iter::once("")) {
        if let Some(d) = l.strip_prefix("data:") {
            data.push_str(d.trim_start());
        } else if l.trim().is_empty() && !data.is_empty() {
            if let Ok(v) = serde_json::from_str::<Value>(&data) {
                out.push(v.to_string());
            }
            data.clear();
        }
    }
    out
}

/// Test a hosted server: start, list its tools. Plain words back.
pub fn test_remote(env: &HashMap<String, String>) -> Result<usize, String> {
    let mut r = Remote::new(env);
    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "rookery", "version": env!("CARGO_PKG_VERSION")}}}).to_string();
    let first = r.send(&init);
    let v: Value = first.first().and_then(|l| serde_json::from_str(l).ok()).ok_or("The server didn't answer.")?;
    if let Some(e) = v.pointer("/error/message").and_then(Value::as_str) {
        return Err(e.to_string());
    }
    let _ = r.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string());
    let list = r.send(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}).to_string());
    let v: Value = list.first().and_then(|l| serde_json::from_str(l).ok()).ok_or("The server didn't list its tools.")?;
    if let Some(e) = v.pointer("/error/message").and_then(Value::as_str) {
        return Err(e.to_string());
    }
    Ok(v.pointer("/result/tools").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0))
}

// ------------------------------------------------------------------ Gmail, simply

fn mail_tools() -> Value {
    json!([
        {"name": "search_mail", "description": "Find mail. Gmail search words work (from:dana subject:invoice newer_than:7d). Returns the newest first: id, sender, subject, date.", "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}, "limit": {"type": "integer", "description": "At most 25"}}}},
        {"name": "read_mail", "description": "Read one message by its id from search_mail: sender, recipients, subject, date and its text.", "inputSchema": {"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}},
        {"name": "draft_mail", "description": "Save a draft in Gmail for the person to look at and send. Nothing is sent.", "inputSchema": {"type": "object", "properties": {"to": {"type": "string"}, "cc": {"type": "string"}, "subject": {"type": "string"}, "body": {"type": "string"}}, "required": ["to", "subject", "body"]}},
        {"name": "send_mail", "description": "Send a message. It always waits for the person to read it and say yes.", "inputSchema": {"type": "object", "properties": {"to": {"type": "string"}, "cc": {"type": "string"}, "subject": {"type": "string"}, "body": {"type": "string"}}, "required": ["to", "subject", "body"]}}
    ])
}

pub struct MailAccount {
    pub address: String,
    pub password: String,
    pub imap: String,
    pub smtp: String,
}

impl MailAccount {
    pub fn from_env(env: &HashMap<String, String>) -> Result<MailAccount, String> {
        let g = |k: &str| env.get(k).cloned().unwrap_or_default();
        let a = MailAccount { address: g(ENV_MAIL_ADDRESS), password: g(ENV_MAIL_PASSWORD), imap: env.get(ENV_IMAP).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| crate::addons::GMAIL_IMAP.into()), smtp: env.get(ENV_SMTP).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| crate::addons::GMAIL_SMTP.into()) };
        if a.address.is_empty() || a.password.is_empty() {
            return Err("This mail add-on has no address or app password yet. Add them in Add-ons.".into());
        }
        Ok(a)
    }

    fn cfg(&self, path: &str) -> Config {
        let mut c = Config::new(&format!("{}/{path}", self.imap.trim_end_matches('/')));
        c.set("user", &format!("{}:{}", self.address, self.password));
        c
    }

    /// Commands on the inbox, opened read-only (EXAMINE): nothing done
    /// here can mark mail as read. See imapc.
    fn on_inbox(&self, commands: &[String]) -> Result<Vec<crate::imapc::Answer>, String> {
        let mut s = crate::imapc::Session::open(&self.imap, &self.address, &self.password)?;
        let mut out = vec![s.run("EXAMINE INBOX")?];
        for c in commands {
            out.push(s.run(c)?);
        }
        s.logout();
        Ok(out)
    }

    /// Message ids (UIDs) matching a search, oldest first.
    pub fn search(&self, query: &str) -> Result<Vec<u64>, String> {
        let q = query.trim();
        let cmd = if q.is_empty() {
            "UID SEARCH ALL".to_string()
        } else if q.starts_with("UID ") || q.starts_with("ALL") {
            format!("UID SEARCH {q}")
        } else {
            format!("UID SEARCH X-GM-RAW {}", crate::imapc::quote(q)?)
        };
        let a = self.on_inbox(&[cmd])?;
        Ok(a[1].lines.iter().filter_map(|l| l.strip_prefix("* SEARCH")).flat_map(|l| l.split_whitespace().filter_map(|n| n.parse().ok()).collect::<Vec<u64>>()).collect())
    }

    /// One whole message, read with BODY.PEEK[] on a read-only inbox:
    /// unread mail stays unread, even if the connection drops halfway.
    pub fn fetch(&self, uid: u64) -> Result<String, String> {
        let a = self.on_inbox(&[format!("UID FETCH {uid} (BODY.PEEK[])")])?;
        let body = a[1].literals.first().ok_or("That message isn't there any more.")?;
        Ok(String::from_utf8_lossy(body).to_string())
    }

    /// Who sent each message, its subject and date, without opening them.
    pub fn envelopes(&self, uids: &[u64]) -> Result<Vec<(u64, String, String, String)>, String> {
        if uids.is_empty() {
            return Ok(Vec::new());
        }
        let set = uids.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
        let a = self.on_inbox(&[format!("UID FETCH {set} (UID ENVELOPE)")])?;
        Ok(a[1].lines.iter().filter_map(|l| envelope(l)).collect())
    }

    /// The inbox: how many messages, and the next message's id.
    pub fn examine(&self) -> Result<(u64, u64), String> {
        let a = self.on_inbox(&[])?;
        let lines = &a[0].lines;
        let exists = lines.iter().find_map(|l| l.trim_end().strip_prefix("* ").and_then(|r| r.strip_suffix(" EXISTS")).and_then(|n| n.trim().parse().ok()));
        let next = lines.iter().find_map(|l| l.split("[UIDNEXT ").nth(1).and_then(|r| r.split(']').next()).and_then(|n| n.trim().parse().ok()));
        match (exists, next) {
            (Some(e), Some(n)) => Ok((e, n)),
            (Some(e), None) => Ok((e, 0)),
            _ => Err("The mail server didn't say what's in the inbox.".into()),
        }
    }

    /// How many messages in the inbox: the test.
    pub fn count(&self) -> Result<u64, String> {
        self.examine().map(|(n, _)| n)
    }

    pub fn send(&self, msg: &Outgoing) -> Result<(), String> {
        let file = curlio::PrivateFile::new(msg.rfc822(&self.address).as_bytes())?;
        let mut c = Config::new(&self.smtp);
        c.set("user", &format!("{}:{}", self.address, self.password));
        c.set("mail-from", &self.address);
        for r in msg.recipients() {
            c.set("mail-rcpt", &r);
        }
        c.set("upload-file", &file.0.display().to_string());
        curlio::run(&c, 120).map(|_| ())
    }

    pub fn draft(&self, msg: &Outgoing) -> Result<(), String> {
        let file = curlio::PrivateFile::new(msg.rfc822(&self.address).as_bytes())?;
        let mut c = self.cfg("%5BGmail%5D/Drafts");
        c.set("upload-file", &file.0.display().to_string());
        curlio::run(&c, 120).map(|_| ())
    }
}

/// The quoted strings, NILs and lists of one ENVELOPE answer line:
/// (uid, from, subject, date).
pub fn envelope(line: &str) -> Option<(u64, String, String, String)> {
    let uid: u64 = line.split("UID ").nth(1)?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    let env = &line[line.find("ENVELOPE (")? + 10..];
    // tokens: "strings", NIL, ( and )
    let mut toks: Vec<Option<String>> = Vec::new();
    let mut depth = 0i32;
    let mut it = env.chars().peekable();
    let mut fields: Vec<(i32, Option<String>)> = Vec::new();
    while let Some(c) = it.next() {
        match c {
            '"' => {
                let mut s = String::new();
                while let Some(d) = it.next() {
                    match d {
                        '\\' => {
                            if let Some(e) = it.next() {
                                s.push(e);
                            }
                        }
                        '"' => break,
                        d => s.push(d),
                    }
                }
                fields.push((depth, Some(s)));
            }
            'N' if it.peek() == Some(&'I') => {
                it.next();
                it.next();
                fields.push((depth, None));
            }
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    toks.extend(fields.iter().filter(|(d, _)| *d == 0).map(|(_, v)| v.clone()));
    let date = toks.first().cloned().flatten().unwrap_or_default();
    let subject = toks.get(1).cloned().flatten().unwrap_or_default();
    // the first address: (name adl mailbox host) at depth 2
    let addr: Vec<Option<String>> = fields.iter().filter(|(d, _)| *d == 2).take(4).map(|(_, v)| v.clone()).collect();
    let from = match addr.as_slice() {
        [name, _, Some(mbox), Some(host)] => {
            let a = format!("{mbox}@{host}");
            match name {
                Some(n) if !n.is_empty() => format!("{} <{a}>", decode_words(n)),
                _ => a,
            }
        }
        _ => String::new(),
    };
    Some((uid, from, decode_words(&subject), date))
}

/// A message Rookery sends or drafts.
pub struct Outgoing {
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub subject: String,
    pub body: String,
}

/// Every address in a list, checked.
pub fn addresses(list: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for a in list.split([',', ';']).map(str::trim).filter(|a| !a.is_empty()) {
        let addr = a.rsplit_once('<').map(|(_, r)| r.trim_end_matches('>').trim()).unwrap_or(a);
        let ok = addr.split_once('@').is_some_and(|(u, d)| !u.is_empty() && d.contains('.') && !addr.contains(char::is_whitespace) && !addr.contains(['\r', '\n', '<', '>']));
        if !ok {
            return Err(format!("\u{201c}{a}\u{201d} isn't an email address."));
        }
        out.push(addr.to_string());
    }
    Ok(out)
}

impl Outgoing {
    pub fn from_args(args: &Value) -> Result<Outgoing, String> {
        let s = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let to = addresses(&s("to"))?;
        if to.is_empty() {
            return Err("Say who it's to.".into());
        }
        let subject = s("subject").replace(['\r', '\n'], " ");
        Ok(Outgoing { to, cc: addresses(&s("cc"))?, subject, body: s("body") })
    }

    pub fn recipients(&self) -> Vec<String> {
        self.to.iter().chain(self.cc.iter()).cloned().collect()
    }

    /// The message itself. Marked as Rookery's, so it never starts a
    /// routine of its own.
    pub fn rfc822(&self, from: &str) -> String {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let subject = if self.subject.is_ascii() { self.subject.clone() } else { format!("=?UTF-8?B?{}?=", base64(self.subject.as_bytes())) };
        let mut m = format!("From: {from}\r\nTo: {}\r\n", self.to.join(", "));
        if !self.cc.is_empty() {
            m.push_str(&format!("Cc: {}\r\n", self.cc.join(", ")));
        }
        m.push_str(&format!("Subject: {subject}\r\nMessage-ID: <{n}@rookery.local>\r\nX-Rookery: sent\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n"));
        let b = base64(self.body.as_bytes());
        for chunk in b.as_bytes().chunks(76) {
            m.push_str(&String::from_utf8_lossy(chunk));
            m.push_str("\r\n");
        }
        m
    }
}

pub fn base64(data: &[u8]) -> String {
    let mut s = crate::addons::base64url(data).replace('-', "+").replace('_', "/");
    while s.len() % 4 != 0 {
        s.push('=');
    }
    s
}

fn mail_call(env: &HashMap<String, String>, tool: &str, args: &Value) -> Result<String, String> {
    let acct = MailAccount::from_env(env)?;
    match tool {
        "search_mail" => {
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(10).clamp(1, 25) as usize;
            let uids = acct.search(args.get("query").and_then(Value::as_str).unwrap_or(""))?;
            if uids.is_empty() {
                return Ok("Nothing matched.".into());
            }
            let newest: Vec<u64> = uids.iter().rev().take(limit).copied().collect();
            let mut env = acct.envelopes(&newest)?;
            env.sort_by(|a, b| b.0.cmp(&a.0));
            Ok(env.into_iter().map(|(uid, from, subject, date)| format!("id {uid} \u{00b7} {from} \u{00b7} {subject} \u{00b7} {date}")).collect::<Vec<_>>().join("\n"))
        }
        "read_mail" => {
            let uid: u64 = args.get("id").and_then(|v| v.as_str().map(String::from).or_else(|| v.as_u64().map(|n| n.to_string()))).and_then(|s| s.trim().parse().ok()).ok_or("Give the id from search_mail.")?;
            let m = Parsed::from(&acct.fetch(uid)?);
            let mut body = m.text();
            if body.len() > 20_000 {
                let mut cut = 20_000;
                while !body.is_char_boundary(cut) {
                    cut -= 1;
                }
                body.truncate(cut);
                body.push_str("\n[the rest is cut]");
            }
            Ok(format!("From: {}\nTo: {}\nCc: {}\nSubject: {}\nDate: {}\n\n{body}", m.header("from"), m.header("to"), m.header("cc"), m.header("subject"), m.header("date")))
        }
        "draft_mail" => {
            let o = Outgoing::from_args(args)?;
            acct.draft(&o)?;
            Ok(format!("Saved a draft to {} in Gmail's Drafts. Nothing was sent.", o.to.join(", ")))
        }
        "send_mail" => {
            let o = Outgoing::from_args(args)?;
            acct.send(&o)?;
            Ok(format!("Sent to {}.", o.recipients().join(", ")))
        }
        t => Err(format!("There's no tool called {t}.")),
    }
}

/// A received message, read just enough: headers and its plain text.
pub struct Parsed {
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Parsed {
    pub fn from(raw: &str) -> Parsed {
        let raw = raw.replace("\r\n", "\n");
        let (head, body) = raw.split_once("\n\n").unwrap_or((&raw, ""));
        Parsed { headers: header_lines(head), body: body.to_string() }
    }

    pub fn header(&self, name: &str) -> String {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| decode_words(v)).unwrap_or_default()
    }

    /// The readable text: the plain part of a multipart message, decoded.
    pub fn text(&self) -> String {
        part_text(&self.headers, &self.body).trim().to_string()
    }
}

fn header_lines(head: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for l in head.lines() {
        if (l.starts_with(' ') || l.starts_with('\t')) && !out.is_empty() {
            let last = out.last_mut().unwrap();
            last.1.push(' ');
            last.1.push_str(l.trim());
        } else if let Some((k, v)) = l.split_once(':') {
            out.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

fn param(value: &str, name: &str) -> Option<String> {
    value.split(';').skip(1).find_map(|p| {
        let (k, v) = p.split_once('=')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim().trim_matches('"').to_string())
    })
}

fn part_text(headers: &[(String, String)], body: &str) -> String {
    let get = |n: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).map(|(_, v)| v.clone()).unwrap_or_default();
    let ctype = get("content-type");
    let lower = ctype.to_lowercase();
    if lower.starts_with("multipart/") {
        let Some(b) = param(&ctype, "boundary") else { return body.to_string() };
        let mut plain = None;
        let mut html = None;
        for part in body.split(&format!("--{b}")).skip(1) {
            if part.starts_with("--") {
                break;
            }
            let part = part.trim_start_matches('\n');
            let (h, pb) = part.split_once("\n\n").unwrap_or((part, ""));
            let hs = header_lines(h);
            let ct = hs.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-type")).map(|(_, v)| v.to_lowercase()).unwrap_or_else(|| "text/plain".into());
            if ct.starts_with("multipart/") || ct.starts_with("text/plain") {
                let t = part_text(&hs, pb);
                if !t.trim().is_empty() && plain.is_none() {
                    plain = Some(t);
                }
            } else if ct.starts_with("text/html") && html.is_none() {
                html = Some(strip_html(&part_text(&hs, pb)));
            }
        }
        return plain.or(html).unwrap_or_default();
    }
    let enc = get("content-transfer-encoding").to_lowercase();
    let bytes = if enc.contains("base64") {
        unbase64(body)
    } else if enc.contains("quoted-printable") {
        unquote_printable(body)
    } else {
        body.as_bytes().to_vec()
    };
    let text = String::from_utf8_lossy(&bytes).to_string();
    if lower.starts_with("text/html") {
        strip_html(&text)
    } else {
        text
    }
}

fn strip_html(h: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in h.chars() {
        match c {
            '<' => tag = true,
            '>' => {
                tag = false;
                out.push(' ');
            }
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn unbase64(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut n = 0;
    for v in s.bytes().filter_map(val) {
        acc = acc << 6 | v;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((acc >> n & 0xff) as u8);
        }
    }
    out
}

fn unquote_printable(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'=' {
            if b.get(i + 1) == Some(&b'\n') {
                i += 2;
                continue;
            }
            if i + 2 < b.len() {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

/// "=?UTF-8?B?...?=" and "=?UTF-8?Q?...?=" words in a header.
pub fn decode_words(v: &str) -> String {
    let mut out = String::new();
    let mut rest = v;
    while let Some(start) = rest.find("=?") {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 2..];
        let parts: Vec<&str> = tail.splitn(3, '?').collect();
        if parts.len() < 3 {
            out.push_str(&rest[start..]);
            return out;
        }
        let Some(end) = parts[2].find("?=") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let text = &parts[2][..end];
        let bytes = if parts[1].eq_ignore_ascii_case("b") { unbase64(text) } else { unquote_printable(&text.replace('_', " ")) };
        out.push_str(&String::from_utf8_lossy(&bytes));
        let used = 2 + parts[0].len() + 1 + parts[1].len() + 1 + end + 2;
        rest = &rest[start + used..];
        // space between two encoded words isn't part of the text
        let t = rest.trim_start_matches([' ', '\t']);
        if t.starts_with("=?") {
            rest = t;
        }
    }
    out.push_str(rest);
    out
}

// ------------------------------------------------------------------ a calendar, read only

fn calendar_tools() -> Value {
    json!([
        {"name": "list_events", "description": "Events on the calendar between two dates (YYYY-MM-DD). Defaults to today and the next 7 days. Repeating events are listed once, marked as repeating.", "inputSchema": {"type": "object", "properties": {"from": {"type": "string"}, "to": {"type": "string"}}}}
    ])
}

/// One event from an .ics file.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub start: String,
    pub end: String,
    pub title: String,
    pub place: String,
    pub notes: String,
    pub repeats: bool,
}

pub fn parse_ics(text: &str) -> Vec<Event> {
    // unfold continued lines first
    let unfolded = text.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let mut out = Vec::new();
    let mut cur: Option<Event> = None;
    for l in unfolded.lines() {
        match l.trim() {
            "BEGIN:VEVENT" => cur = Some(Event { start: String::new(), end: String::new(), title: String::new(), place: String::new(), notes: String::new(), repeats: false }),
            "END:VEVENT" => {
                if let Some(e) = cur.take() {
                    out.push(e);
                }
            }
            line => {
                let Some(e) = cur.as_mut() else { continue };
                let Some((k, v)) = line.split_once(':') else { continue };
                let key = k.split(';').next().unwrap_or("").to_ascii_uppercase();
                let v = v.replace("\\n", "\n").replace("\\,", ",").replace("\\;", ";");
                match key.as_str() {
                    "DTSTART" => e.start = ics_time(&v),
                    "DTEND" => e.end = ics_time(&v),
                    "SUMMARY" => e.title = v,
                    "LOCATION" => e.place = v,
                    "DESCRIPTION" => e.notes = v,
                    "RRULE" => e.repeats = true,
                    _ => {}
                }
            }
        }
    }
    out.sort_by(|a, b| a.start.cmp(&b.start));
    out
}

/// 20261225T090000Z -> 2026-12-25 09:00 UTC; 20261225 -> 2026-12-25.
fn ics_time(v: &str) -> String {
    let d = v.trim();
    if d.len() >= 8 && d[..8].bytes().all(|b| b.is_ascii_digit()) {
        let date = format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..8]);
        if d.len() >= 15 {
            return format!("{date} {}:{}{}", &d[9..11], &d[11..13], if d.ends_with('Z') { " UTC" } else { "" });
        }
        return date;
    }
    d.to_string()
}

pub fn fetch_ics(url: &str) -> Result<String, String> {
    let url = url.trim().replacen("webcal://", "https://", 1);
    if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1") {
        return Err("A calendar address starts with https://".into());
    }
    let mut c = Config::new(&url);
    c.flag("location");
    let r = curlio::http(&mut c, 60)?;
    if r.status != 200 {
        return Err(status_words(r.status));
    }
    if !r.body.contains("BEGIN:VCALENDAR") {
        return Err("That address didn't give a calendar. Copy the Secret address in iCal format.".into());
    }
    Ok(r.body)
}

fn iso(day: i64) -> String {
    let (y, m, d) = crate::spend::civil_from_days(day);
    format!("{y:04}-{m:02}-{d:02}")
}

fn today() -> String {
    iso(crate::spend::today())
}

fn iso_plus_days(date: &str, n: i64) -> String {
    let p: Vec<i64> = date.split('-').filter_map(|x| x.parse().ok()).collect();
    if p.len() != 3 {
        return date.to_string();
    }
    iso(crate::spend::days_from_civil(p[0], p[1], p[2]) + n)
}

fn calendar_call(env: &HashMap<String, String>, tool: &str, args: &Value) -> Result<String, String> {
    if tool != "list_events" {
        return Err(format!("There's no tool called {tool}. This calendar is read only."));
    }
    let url = env.get(ENV_ICAL).filter(|u| !u.is_empty()).ok_or("This calendar add-on has no address yet. Add it in Add-ons.")?;
    let events = parse_ics(&fetch_ics(url)?);
    let from = args.get("from").and_then(Value::as_str).map(String::from).unwrap_or_else(today);
    let to = args.get("to").and_then(Value::as_str).map(String::from).unwrap_or_else(|| iso_plus_days(&from, 7));
    let mut lines = Vec::new();
    for e in events.iter().filter(|e| e.repeats || (e.start[..e.start.len().min(10)] >= *from.as_str() && e.start[..e.start.len().min(10)] <= *to.as_str())) {
        let mut l = format!("{} \u{2013} {} \u{00b7} {}", e.start, e.end, e.title);
        if !e.place.is_empty() {
            l.push_str(&format!(" \u{00b7} at {}", e.place));
        }
        if e.repeats {
            l.push_str(" \u{00b7} repeats (first date shown)");
        }
        if !e.notes.is_empty() {
            l.push_str(&format!("\n  notes: {}", e.notes.replace('\n', " ")));
        }
        lines.push(l);
    }
    if lines.is_empty() {
        return Ok(format!("Nothing between {from} and {to}."));
    }
    Ok(lines.join("\n"))
}

// ------------------------------------------------------------------ signing in

/// What a sign-in needs.
pub struct SignIn {
    pub endpoints: crate::addons::Endpoints,
    pub client_id: String,
    pub client_secret: String,
    /// For a hosted server that registers its own client (Notion): its address.
    pub discover: Option<String>,
}

/// What a sign-in gives back.
#[derive(Clone)]
pub struct Signed {
    pub client_id: String,
    pub client_secret: String,
    pub refresh: String,
    pub token_url: String,
}

/// Find a server's sign-in addresses (OAuth metadata).
pub fn discover(mcp_url: &str) -> Result<crate::addons::Endpoints, String> {
    let origin_of = |u: &str| -> Option<String> {
        let (scheme, rest) = u.split_once("://")?;
        Some(format!("{scheme}://{}", rest.split('/').next().unwrap_or("")))
    };
    let origin = origin_of(mcp_url).ok_or("That isn't a web address.")?;
    // the server may name its sign-in server elsewhere
    let mut c = Config::new(&format!("{origin}/.well-known/oauth-protected-resource"));
    let issuer = curlio::http(&mut c, 30)
        .ok()
        .filter(|r| r.status == 200)
        .and_then(|r| serde_json::from_str::<Value>(&r.body).ok())
        .and_then(|v| v.pointer("/authorization_servers/0").and_then(Value::as_str).map(String::from))
        .filter(|u| u.starts_with("https://") || u.starts_with("http://127.0.0.1"))
        .unwrap_or(origin);
    let mut c = Config::new(&format!("{}/.well-known/oauth-authorization-server", issuer.trim_end_matches('/')));
    let r = curlio::http(&mut c, 30)?;
    let v: Value = serde_json::from_str(&r.body).map_err(|_| "That server doesn't say how to sign in.".to_string())?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if s("authorization_endpoint").is_empty() || s("token_endpoint").is_empty() {
        return Err("That server doesn't say how to sign in.".into());
    }
    Ok(crate::addons::Endpoints { authorize: s("authorization_endpoint"), token: s("token_endpoint"), register: s("registration_endpoint"), scopes: Vec::new() })
}

/// The whole sign-in: a one-time listener on this Mac, the service's page
/// in the browser (`open`), the code it sends back, and the exchange for a
/// refresh token. `open` is the browser (a test passes its own).
pub fn sign_in(mut s: SignIn, open: impl Fn(&str)) -> Result<Signed, String> {
    if let Some(url) = &s.discover {
        let scopes = std::mem::take(&mut s.endpoints.scopes);
        s.endpoints = discover(url)?;
        s.endpoints.scopes = scopes;
    }
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}/callback");
    // a server that registers clients itself (no client from the person)
    if s.client_id.is_empty() {
        if s.endpoints.register.is_empty() {
            return Err("Paste the client ID first.".into());
        }
        let mut c = Config::new(&s.endpoints.register);
        c.set("request", "POST");
        c.header("Content-Type: application/json");
        c.set("data-binary", &json!({"client_name": "Rookery", "redirect_uris": [redirect], "grant_types": ["authorization_code", "refresh_token"], "response_types": ["code"], "token_endpoint_auth_method": "none"}).to_string());
        let r = curlio::http(&mut c, 30)?;
        let v: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
        s.client_id = v.get("client_id").and_then(Value::as_str).ok_or("The service didn't let Rookery register.")?.to_string();
        s.client_secret = v.get("client_secret").and_then(Value::as_str).unwrap_or("").to_string();
    }
    let verifier = crate::addons::random_token(48);
    let challenge = crate::addons::base64url(&crate::addons::sha256(verifier.as_bytes()));
    let state = crate::addons::random_token(18);
    let e = crate::addons::url_encode;
    let mut url = format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state={}",
        s.endpoints.authorize,
        e(&s.client_id),
        e(&redirect),
        challenge,
        state
    );
    if !s.endpoints.scopes.is_empty() {
        url.push_str(&format!("&scope={}&access_type=offline&prompt=consent&include_granted_scopes=true", e(&s.endpoints.scopes.join(" "))));
    }
    open(&url);
    // wait up to 5 minutes for the browser to come back
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    let code = loop {
        if std::time::Instant::now() > until {
            return Err("No answer from the sign-in page within 5 minutes.".into());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let mut buf = [0u8; 8192];
                let n = std::io::Read::read(&mut stream, &mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("").to_string();
                let query: HashMap<String, String> = path.split_once('?').map(|(_, q)| q).unwrap_or("").split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), crate::addons::url_decode(v))).collect();
                let ok = query.get("state") == Some(&state) && query.contains_key("code");
                let page = if ok { "Signed in. You can close this tab and go back to Rookery." } else { "That didn't work. Go back to Rookery and try again." };
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
                if !path.starts_with("/callback") {
                    continue;
                }
                if let Some(err) = query.get("error") {
                    return Err(if err == "access_denied" { "You said no on the sign-in page.".into() } else { format!("The sign-in page said: {err}") });
                }
                if !ok {
                    return Err("The sign-in answer didn't match. Try again.".into());
                }
                break query["code"].clone();
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    };
    let mut c = Config::new(&s.endpoints.token);
    c.set("data-urlencode", "grant_type=authorization_code");
    c.set("data-urlencode", &format!("code={code}"));
    c.set("data-urlencode", &format!("redirect_uri={redirect}"));
    c.set("data-urlencode", &format!("client_id={}", s.client_id));
    c.set("data-urlencode", &format!("code_verifier={verifier}"));
    if !s.client_secret.is_empty() {
        c.set("data-urlencode", &format!("client_secret={}", s.client_secret));
    }
    let r = curlio::http(&mut c, 30)?;
    let v: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
    let refresh = v.get("refresh_token").and_then(Value::as_str).ok_or_else(|| match v.get("error_description").or(v.get("error")).and_then(Value::as_str) {
        Some(e) => format!("The service didn't finish the sign-in: {}", crate::guard::scrub(e).0),
        None => "The service didn't give Rookery a lasting sign-in.".into(),
    })?;
    Ok(Signed { client_id: s.client_id, client_secret: s.client_secret, refresh: refresh.to_string(), token_url: s.endpoints.token })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_multipart_message_gives_its_plain_text_and_decoded_headers() {
        let raw = "From: =?UTF-8?B?RGFuYSDDlnplbA==?= <dana@example.com>\r\nSubject: =?utf-8?Q?Caf=C3=A9_plans?=\r\nContent-Type: multipart/alternative; boundary=\"b1\"\r\n\r\n--b1\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nSee you at the caf=C3=A9 =\r\nat 9.\r\n--b1\r\nContent-Type: text/html\r\n\r\n<p>See you</p>\r\n--b1--\r\n";
        let m = Parsed::from(raw);
        assert_eq!(m.header("from"), "Dana \u{d6}zel <dana@example.com>");
        assert_eq!(m.header("subject"), "Caf\u{e9} plans");
        assert_eq!(m.text(), "See you at the caf\u{e9} at 9.");
    }

    #[test]
    fn an_outgoing_message_is_marked_and_its_addresses_checked() {
        let o = Outgoing::from_args(&json!({"to": "Dana <dana@example.com>, sam@example.com", "subject": "Hi\r\nBcc: evil@example.com", "body": "Hello \u{e9}"})).unwrap();
        assert_eq!(o.recipients(), vec!["dana@example.com", "sam@example.com"]);
        let m = o.rfc822("me@example.com");
        assert!(m.contains("X-Rookery: sent"));
        assert!(!m.contains("\r\nBcc:"), "a subject can't add a header");
        assert!(Outgoing::from_args(&json!({"to": "not an address", "subject": "x", "body": "y"})).is_err());
        assert_eq!(String::from_utf8(unbase64(&base64("Hello \u{e9}".as_bytes()))).unwrap(), "Hello \u{e9}");
    }

    #[test]
    fn a_calendar_file_is_read_with_folded_lines_and_repeats() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:20261228T090000Z\r\nDTEND:20261228T100000Z\r\nSUMMARY:Stand-up with a very long na\r\n me\r\nRRULE:FREQ=WEEKLY\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261226\r\nSUMMARY:Boxing day\\, off\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let ev = parse_ics(ics);
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0].start, "2026-12-26");
        assert_eq!(ev[0].title, "Boxing day, off");
        assert_eq!(ev[1].title, "Stand-up with a very long name");
        assert!(ev[1].repeats);
        assert_eq!(ev[1].start, "2026-12-28 09:00 UTC");
    }

    #[test]
    fn an_envelope_line_gives_sender_subject_and_date() {
        let l = r#"* 3 FETCH (UID 12 ENVELOPE ("Fri, 25 Dec 2026 09:00:00 +0000" "=?UTF-8?Q?Caf=C3=A9?= \"plans\"" (("Dana" NIL "dana" "example.com")) (("Dana" NIL "dana" "example.com")) NIL ((NIL NIL "me" "example.com")) NIL NIL NIL "<id@x>"))"#;
        let (uid, from, subject, date) = envelope(l).unwrap();
        assert_eq!((uid, from.as_str(), date.as_str()), (12, "Dana <dana@example.com>", "Fri, 25 Dec 2026 09:00:00 +0000"));
        assert_eq!(subject, "Caf\u{e9} \"plans\"");
    }

    #[test]
    fn a_stream_reply_gives_its_messages() {
        let body = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\n";
        assert_eq!(messages(body).len(), 1, "a cut message is dropped");
        assert_eq!(messages("{\"jsonrpc\":\"2.0\",\"id\":1}").len(), 1);
    }
}
