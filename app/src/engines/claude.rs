// Rookery — the Claude engine: Claude Code run headless.
//
// `claude -p <message> --output-format stream-json --verbose
//  --include-partial-messages` prints one JSON object per line. We read the
// session id, streamed text, tool calls, refusals and token usage from it.
// Claude Code keeps its own sign-in (macOS Keychain); Rookery never sees it.

use super::{EngineEvent, LineParser, RunSpec};
use crate::model::Permission;
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

pub const PROGRAM: &str = "claude";
pub const DISPLAY: &str = "Claude Code";
pub const INSTALL: &str = "curl -fsSL https://claude.ai/install.sh | bash";

/// A long agent run can take a while; past this Rookery stops it.
pub const TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// The command-line arguments for one message.
///
/// Every run passes `--permission-prompts none`, so a run never hangs waiting
/// for an approval nobody is there to give. Anything refused comes back in
/// the result's `permission_denials`, which Rookery turns into approval cards.
///
/// The three levels map onto Claude Code's own permission modes:
/// - Inside its folder: `acceptEdits`: creates and edits files in its folder
///   and runs basic file commands there; any other command, network access or
///   path outside the folder is refused.
/// - Ask first: `default` (manual): reads its folder; every edit and command
///   is refused and shown to you as a card. Allow re-runs it with exactly that
///   action permitted.
/// - Act freely: `auto`: acts without asking, while Claude Code's own safety
///   review blocks risky actions. Where auto mode isn't available, Claude
///   Code falls back to manual, which is the safe direction.
///
/// `grants` are rules the person allowed on a card, for this run only.
/// The message itself goes in on stdin, so it can never be read as a flag.
/// Claude Code's built-in tools an agent gets. No Skill tool: its menu put
/// every skill's description in every turn. Agents reach every skill with
/// Rookery's find_skill and use_skill instead (see skillfind.rs).
pub const AGENT_TOOLS: &str = "Bash,Read,Edit,Write,Grep,Glob,WebFetch,WebSearch,TodoWrite";

pub fn args(permission: Permission, session: Option<&str>, grants: &[String]) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "-p".into(),
        "--output-format".into(),
        "stream-json".into(),
        "--verbose".into(),
        "--include-partial-messages".into(),
        "--permission-prompts".into(),
        "none".into(),
        "--permission-mode".into(),
        mode(permission).into(),
        // Ignore settings and MCP servers that ship inside the agent's folder.
        // Without this, `claude -p` runs a folder's hooks and connects its
        // .mcp.json servers with no trust prompt, and a folder's allow rules
        // could widen the permission level. Your own user settings still load.
        "--setting-sources".into(),
        "user".into(),
        "--strict-mcp-config".into(),
        // Only the built-in tools an agent uses. The rest (subagents, plan
        // mode, worktrees, schedules...) cost about 15k tokens on every turn.
        "--tools".into(),
        AGENT_TOOLS.into(),
    ];
    // Saved ids and grants come from state.json or an imported backup. Claude
    // Code would read one that starts with `-` as a flag, so drop it.
    if let Some(id) = session.filter(|s| !s.is_empty() && !s.starts_with('-')) {
        a.push("--resume".into());
        a.push(id.into());
    }
    let mut grants = grants.iter().filter(|g| !g.starts_with('-')).peekable();
    if grants.peek().is_some() {
        a.push("--allowedTools".into());
        a.extend(grants.cloned());
    }
    a
}

/// Give this run Rookery's own tools (messaging, memory). Only the Rookery
/// server is loaded (`--strict-mcp-config` stays), and its tools are allowed
/// at every permission level, since they only reach Rookery itself.
pub fn add_bridge(spec: &mut RunSpec, bridge: &crate::bridge::ToolBridge) {
    let rules = bridge.claude_rules();
    match spec.args.iter().position(|a| a == "--allowedTools") {
        Some(p) => {
            for (k, r) in rules.into_iter().enumerate() {
                spec.args.insert(p + 1 + k, r);
            }
        }
        None => {
            spec.args.push("--allowedTools".into());
            spec.args.extend(rules);
        }
    }
    if bridge.browser.is_some() {
        // The first start downloads the browser server, which can take a while.
        spec.env.push(("MCP_TIMEOUT".into(), "90000".into()));
    }
    // Signing in, or a visit waiting for the person, can take minutes.
    spec.env.push(("MCP_TOOL_TIMEOUT".into(), crate::bridge::call_timeout("ask_person_to_sign_in").as_millis().to_string()));
    spec.args.push("--mcp-config".into());
    spec.args.push(bridge.claude_config());
}

/// Rookery's brief for the agent: who it is, its team and its memory.
/// Sent as an addition to the system prompt on every run, so edits show up
/// at once.
pub fn add_brief(spec: &mut RunSpec, brief: &str) {
    if !brief.trim().is_empty() {
        spec.args.push("--append-system-prompt".into());
        spec.args.push(brief.to_string());
    }
}

/// The most one run may spend (Claude Code stops the run there), at least a
/// cent so a run can start.
pub fn budget_args(usd: f64) -> Vec<String> {
    vec!["--max-budget-usd".into(), format!("{:.2}", usd.max(0.01))]
}

pub fn mode(permission: Permission) -> &'static str {
    match permission {
        Permission::Workspace => "acceptEdits",
        Permission::Ask => "default",
        Permission::Full => "auto",
    }
}

/// The rule that allows exactly one refused action, or `None` when it can't
/// be allowed that narrowly. A Bash rule ending in ` *` matches any
/// arguments, and `)` or a new line could end the rule early, so commands
/// with those are never offered as a one-off.
pub fn grant_for(tool: &str, input: &Value) -> Option<String> {
    match tool {
        "Bash" => {
            let cmd = input.get("command").and_then(Value::as_str)?.trim();
            if cmd.is_empty()
                || cmd.contains('*')
                || cmd.contains(')')
                || cmd.contains('(')
                || cmd.contains('\n')
            {
                return None;
            }
            Some(format!("Bash({cmd})"))
        }
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let path = input
                .get("file_path")
                .or_else(|| input.get("notebook_path"))
                .and_then(Value::as_str)?;
            if !path.starts_with('/')
                || path.contains('*')
                || path.contains(')')
                || path.contains('\n')
            {
                return None;
            }
            // `//` marks an absolute path in a permission rule.
            Some(format!("Edit(/{path})"))
        }
        // Other tools (web fetch, search) are allowed by name for one run.
        t if !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
            Some(t.to_string())
        }
        _ => None,
    }
}

pub fn spec(
    prompt: &str,
    permission: Permission,
    session: Option<&str>,
    grants: &[String],
    cwd: PathBuf,
) -> RunSpec {
    RunSpec {
        program: PROGRAM.into(),
        args: args(permission, session, grants),
        cwd,
        stdin: Some(prompt.to_string()),
        timeout: TIMEOUT,
        display: DISPLAY.into(),
        install_hint: INSTALL.into(),
        env: Vec::new(),
    }
}

#[derive(Default)]
pub struct Parser {
    /// Text for the current assistant message already arrived as deltas, so
    /// the full message that follows must not add it again.
    saw_delta: bool,
    /// A `result` line was seen, so the run has already ended.
    ended: bool,
    /// Also report each call and its result for a project's record.
    proof: bool,
}

impl Parser {
    /// Also report each call and its result (a project's run).
    pub fn recording(mut self, on: bool) -> Parser {
        self.proof = on;
        self
    }
    pub fn new() -> Parser {
        Parser::default()
    }
}

fn usage_total(u: &Value) -> Option<u32> {
    let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
    let total = n("input_tokens")
        + n("cache_read_input_tokens")
        + n("cache_creation_input_tokens")
        + n("output_tokens");
    (total > 0).then(|| total.min(u32::MAX as u64) as u32)
}

fn tool_detail(input: &Value) -> String {
    super::tool_detail(input)
}

impl LineParser for Parser {
    fn parse(&mut self, line: &str) -> Vec<EngineEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            // Not JSON (a warning line, say): ignore it rather than fail.
            return Vec::new();
        };
        let mut out = Vec::new();
        let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "system" => {
                if v.get("subtype").and_then(Value::as_str) == Some("init") {
                    if let Some(id) = v.get("session_id").and_then(Value::as_str) {
                        out.push(EngineEvent::Session(id.to_string()));
                    }
                }
            }
            "stream_event" => {
                let ev = v.get("event").unwrap_or(&Value::Null);
                match ev.get("type").and_then(Value::as_str) {
                    Some("message_start") => self.saw_delta = false,
                    Some("content_block_delta") => {
                        let d = ev.get("delta").unwrap_or(&Value::Null);
                        if d.get("type").and_then(Value::as_str) == Some("text_delta") {
                            if let Some(t) = d.get("text").and_then(Value::as_str) {
                                self.saw_delta = true;
                                out.push(EngineEvent::Text(t.to_string()));
                            }
                        }
                    }
                    _ => {}
                }
            }
            "user" => {
                // a tool's result, on the main thread
                if v.get("parent_tool_use_id").is_some_and(|p| !p.is_null()) {
                    return out;
                }
                let blocks = v.get("message").and_then(|m| m.get("content")).and_then(Value::as_array).cloned().unwrap_or_default();
                for b in blocks {
                    if b.get("type").and_then(Value::as_str) != Some("tool_result") {
                        continue;
                    }
                    let failed = b.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                    let text = match b.get("content") {
                        Some(Value::String(t)) => t.clone(),
                        Some(Value::Array(parts)) => parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"),
                        _ => String::new(),
                    };
                    if self.proof {
                        let id = b.get("tool_use_id").and_then(Value::as_str).unwrap_or("").to_string();
                        out.push(EngineEvent::Got { id, failed, text: super::both_ends(&text, super::PROOF_OUT) });
                    }
                    out.push(EngineEvent::ToolResult { failed, text: text.chars().take(600).collect() });
                }
            }
            "rate_limit_event" => {
                let info = v.get("rate_limit_info").unwrap_or(&Value::Null);
                if info.get("status").and_then(Value::as_str) == Some("rejected") {
                    if let Some(at) = info.get("resetsAt").and_then(Value::as_i64) {
                        out.push(EngineEvent::LimitResets(at));
                    }
                }
            }
            // "You've hit your session limit": the run's error says it too,
            // so it isn't shown as the agent's own answer
            "assistant" if v.get("error").and_then(Value::as_str) == Some("rate_limit") => {}
            "assistant" => {
                // Subagent messages carry a parent id; only show the main thread.
                if v.get("parent_tool_use_id")
                    .map(|p| !p.is_null())
                    .unwrap_or(false)
                {
                    return out;
                }
                let msg = v.get("message").unwrap_or(&Value::Null);
                if let Some(blocks) = msg.get("content").and_then(Value::as_array) {
                    for b in blocks {
                        match b.get("type").and_then(Value::as_str) {
                            Some("text") if !self.saw_delta => {
                                if let Some(t) = b.get("text").and_then(Value::as_str) {
                                    out.push(EngineEvent::Text(t.to_string()));
                                }
                            }
                            Some("tool_use") => {
                                let name = b.get("name").and_then(Value::as_str).unwrap_or("Tool");
                                let input = b.get("input").unwrap_or(&Value::Null);
                                if self.proof {
                                    let id = b.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                                    out.push(EngineEvent::Did { id, what: name.to_string(), detail: super::call_detail(input) });
                                }
                                if name == "mcp__rookery__use_skill" {
                                    let skill = input.get("name").and_then(Value::as_str).unwrap_or("");
                                    out.push(EngineEvent::Tool { name: super::USED_SKILL.into(), detail: skill.trim().to_string() });
                                    continue;
                                }
                                if name == "Skill" {
                                    // Claude Code loads a skill through its Skill tool
                                    let skill = input.get("skill").or_else(|| input.get("command")).and_then(Value::as_str).unwrap_or("");
                                    out.push(EngineEvent::Tool { name: super::USED_SKILL.into(), detail: skill.trim().trim_start_matches('/').to_string() });
                                    continue;
                                }
                                let detail = tool_detail(input);
                                out.push(EngineEvent::Tool {
                                    name: name.to_string(),
                                    detail,
                                });
                            }
                            _ => {}
                        }
                    }
                }
                if let Some(n) = msg.get("usage").and_then(usage_total) {
                    out.push(EngineEvent::Usage(n));
                }
                self.saw_delta = false;
            }
            "result" => {
                self.ended = true;
                if let Some(id) = v.get("session_id").and_then(Value::as_str) {
                    out.push(EngineEvent::Session(id.to_string()));
                }
                if let Some(denials) = v.get("permission_denials").and_then(Value::as_array) {
                    let mut seen = std::collections::BTreeSet::new();
                    for d in denials {
                        let tool = d.get("tool_name").and_then(Value::as_str).unwrap_or("");
                        let input = d.get("tool_input").unwrap_or(&Value::Null);
                        let detail = input
                            .get("command")
                            .and_then(Value::as_str)
                            .map(|c| c.chars().take(600).collect::<String>())
                            .unwrap_or_else(|| tool_detail(input));
                        if !seen.insert((tool.to_string(), detail.clone())) {
                            continue;
                        }
                        let action = match tool {
                            "Bash" => "Run a command".to_string(),
                            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
                                "Change a file".to_string()
                            }
                            "WebFetch" | "WebSearch" => "Use the web".to_string(),
                            "" => "Take an action".to_string(),
                            t => format!("Use {t}"),
                        };
                        out.push(EngineEvent::NeedsApproval {
                            action,
                            detail,
                            grant: grant_for(tool, input).unwrap_or_default(),
                        });
                    }
                }
                if let Some(u) = v.get("usage") {
                    let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
                    // the model that did most of the work (a run can also
                    // call a small model for titles and the like)
                    let model = v
                        .get("modelUsage")
                        .and_then(Value::as_object)
                        .and_then(|m| {
                            m.iter()
                                .max_by(|a, b| {
                                    let c = |x: &Value| x.get("costUSD").and_then(Value::as_f64).unwrap_or(0.0);
                                    c(a.1).partial_cmp(&c(b.1)).unwrap_or(std::cmp::Ordering::Equal)
                                })
                                .map(|(k, _)| k.clone())
                        })
                        .unwrap_or_default();
                    let spend = super::Spend {
                        model,
                        input: n("input_tokens"),
                        cached: n("cache_read_input_tokens"),
                        cache_write: n("cache_creation_input_tokens"),
                        output: n("output_tokens"),
                        cost_usd: v.get("total_cost_usd").and_then(Value::as_f64),
                    };
                    if spend.input + spend.cached + spend.cache_write + spend.output > 0 {
                        out.push(EngineEvent::Spend(spend));
                    }
                }
                let is_error = v.get("is_error").and_then(Value::as_bool).unwrap_or(false)
                    || v.get("subtype")
                        .and_then(Value::as_str)
                        .is_some_and(|s| s != "success");
                if is_error {
                    let budget = v.get("subtype").and_then(Value::as_str).is_some_and(|s| s.contains("budget"));
                    let why = v
                        .get("result")
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| v.get("errors").and_then(|e| e.get(0)).and_then(Value::as_str).filter(|s| !budget && !s.trim().is_empty()))
                        .unwrap_or(if budget { "it reached the most this run was allowed to spend" } else { "the run failed" });
                    out.push(EngineEvent::Error(super::explain(DISPLAY, why)));
                } else {
                    out.push(EngineEvent::Done);
                }
            }
            _ => {}
        }
        out
    }

    fn finish(&mut self, code: Option<i32>) -> Vec<EngineEvent> {
        if self.ended || code == Some(0) {
            return Vec::new();
        }
        // No result line: let the runner report the exit code and stderr.
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tools_result_is_read_failed_or_not() {
        use super::*;
        let mut p = Parser::new();
        let ok = p.parse(r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"3 passed"}]}}"#);
        assert_eq!(ok, vec![EngineEvent::ToolResult { failed: false, text: "3 passed".into() }]);
        let bad = p.parse(r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t2","is_error":true,"content":[{"type":"text","text":"Exit code 1 FAILED"}]}]}}"#);
        assert_eq!(bad, vec![EngineEvent::ToolResult { failed: true, text: "Exit code 1 FAILED".into() }]);
        // a subagent's results stay out
        assert!(p.parse(r#"{"type":"user","parent_tool_use_id":"x","message":{"content":[{"type":"tool_result","content":"hi"}]}}"#).is_empty());
    }

    use super::*;

    /// A run in the shape Claude Code's stream-json output takes: init,
    /// streamed text, the full message, a tool call, and the result.
    const SAMPLE: &str = include_str!("../../tests/samples/claude.jsonl");

    fn parse_all(text: &str) -> Vec<EngineEvent> {
        let mut p = Parser::new();
        text.lines().flat_map(|l| p.parse(l)).collect()
    }

    #[test]
    fn the_sample_becomes_the_expected_events() {
        let evs = parse_all(SAMPLE);
        assert_eq!(
            evs,
            vec![
                EngineEvent::Session("sess-123".into()),
                EngineEvent::Text("Hello".into()),
                EngineEvent::Text(", David.".into()),
                EngineEvent::Usage(1_530),
                EngineEvent::Tool {
                    name: "Write".into(),
                    detail: "/tmp/agent/notes.md".into()
                },
                EngineEvent::Usage(1_700),
                EngineEvent::ToolResult { failed: false, text: "ok".into() },
                EngineEvent::Session("sess-123".into()),
                EngineEvent::NeedsApproval {
                    action: "Run a command".into(),
                    detail: "npm test".into(),
                    grant: "Bash(npm test)".into()
                },
                EngineEvent::Spend(crate::engines::Spend { model: String::new(), input: 50, cached: 0, cache_write: 0, output: 30, cost_usd: Some(0.01) }),
                EngineEvent::Done,
            ]
        );
    }

    #[test]
    fn text_is_not_doubled_when_both_deltas_and_the_full_message_arrive() {
        let text: String = parse_all(SAMPLE)
            .into_iter()
            .filter_map(|e| {
                if let EngineEvent::Text(t) = e {
                    Some(t)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(text, "Hello, David.");
    }

    #[test]
    fn without_deltas_the_full_message_text_is_used() {
        let line = r#"{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"text","text":"Whole answer"}]}}"#;
        assert_eq!(
            parse_all(line),
            vec![EngineEvent::Text("Whole answer".into())]
        );
    }

    #[test]
    fn a_run_stopped_at_its_budget_says_so() {
        let line = r#"{"type":"result","subtype":"error_max_budget_usd","is_error":true,"session_id":"s","total_cost_usd":0.51}"#;
        let ev = parse_all(line);
        assert!(ev.iter().any(|e| matches!(e, EngineEvent::Error(m) if m.contains("most this run was allowed to spend"))), "{ev:?}");
        assert_eq!(budget_args(0.004), vec!["--max-budget-usd".to_string(), "0.01".to_string()]);
    }

    #[test]
    fn an_error_result_reads_as_a_plain_sentence() {
        let line = r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in · Please run /login","session_id":"s"}"#;
        let evs = parse_all(line);
        assert!(matches!(evs.last(), Some(EngineEvent::Error(m)) if m.contains("signed out")));
    }

    #[test]
    fn subagent_messages_and_junk_lines_are_ignored() {
        let lines = "not json at all\n{\"type\":\"assistant\",\"parent_tool_use_id\":\"toolu_1\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"inner\"}]}}";
        assert!(parse_all(lines).is_empty());
    }

    #[test]
    fn args_never_wait_for_approval_and_resume_the_session() {
        let a = args(Permission::Workspace, Some("sess-9"), &[]);
        let s = a.join(" ");
        assert!(
            s.starts_with("-p --output-format stream-json --verbose --include-partial-messages")
        );
        assert!(s.contains("--permission-prompts none"));
        assert!(s.contains("--permission-mode acceptEdits"));
        assert!(s.ends_with("--resume sess-9"));
        let ask = args(Permission::Ask, None, &[]).join(" ");
        assert!(ask.contains("--permission-mode default") && !ask.contains("--resume"));
    }

    #[test]
    fn the_message_goes_on_stdin_never_in_the_arguments() {
        let tricky = "--dangerously-skip-permissions; echo \"$(whoami)\"";
        let s = spec(tricky, Permission::Ask, None, &[], std::env::temp_dir());
        assert_eq!(s.stdin.as_deref(), Some(tricky));
        assert!(!s
            .args
            .iter()
            .any(|a| a.contains("whoami") || a.contains("dangerously")));
    }

    #[test]
    fn each_level_maps_to_one_claude_mode_and_never_bypasses() {
        for (p, m) in [
            (Permission::Workspace, "acceptEdits"),
            (Permission::Ask, "default"),
            (Permission::Full, "auto"),
        ] {
            let a = args(p, None, &[]).join(" ");
            assert!(a.contains(&format!("--permission-mode {m}")), "{a}");
            assert!(a.contains("--permission-prompts none"));
            assert!(!a.contains("bypassPermissions") && !a.contains("dangerously"));
            assert!(!a.contains("--allowedTools"), "no standing grants: {a}");
            assert!(a.contains("--setting-sources user") && a.contains("--strict-mcp-config"));
        }
    }

    #[test]
    fn a_saved_session_or_grant_is_never_read_as_a_flag() {
        let flag = "--dangerously-skip-permissions";
        let plain = args(Permission::Ask, None, &[]);
        assert_eq!(args(Permission::Ask, Some(flag), &[flag.into()]), plain);
        let kept = args(Permission::Ask, None, &[flag.into(), "Bash(ls)".into()]);
        assert_eq!(&kept[plain.len()..], &["--allowedTools".to_string(), "Bash(ls)".to_string()]);
    }

    #[test]
    fn an_allowed_card_grants_exactly_that_action_for_one_run() {
        let a = args(Permission::Ask, Some("s"), &["Bash(npm test)".into()]);
        let n = a.len();
        assert_eq!(
            &a[n - 2..],
            &["--allowedTools".to_string(), "Bash(npm test)".to_string()]
        );
    }

    #[test]
    fn wide_or_tricky_commands_are_never_offered_as_a_one_off() {
        let g = |cmd: &str| grant_for("Bash", &serde_json::json!({ "command": cmd }));
        assert_eq!(g("npm test"), Some("Bash(npm test)".into()));
        assert_eq!(g("rm -rf *"), None, "a trailing * would match anything");
        assert_eq!(g("echo ) && rm -rf ~"), None);
        assert_eq!(g("ls\nrm -rf ~"), None);
        assert_eq!(g(""), None);
        let e = grant_for(
            "Write",
            &serde_json::json!({ "file_path": "/Users/d/proj/a.md" }),
        );
        assert_eq!(e, Some("Edit(//Users/d/proj/a.md)".into()));
        assert_eq!(
            grant_for("Edit", &serde_json::json!({ "file_path": "relative.md" })),
            None
        );
        assert_eq!(
            grant_for("WebFetch", &serde_json::json!({})),
            Some("WebFetch".into())
        );
        assert_eq!(grant_for("mcp__x(y)", &serde_json::json!({})), None);
    }
}
