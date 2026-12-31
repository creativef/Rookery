// Rookery — the Codex engine: OpenAI's Codex CLI run headless.
//
// `codex exec --json` prints one JSON event per line: thread.started,
// item.started / item.completed (agent messages, commands, file changes),
// turn.completed with token usage, turn.failed and error. Codex keeps its
// own sign-in (~/.codex or the Keychain); Rookery never sees it.

use super::{EngineEvent, LineParser, RunSpec};
use crate::model::Permission;
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

pub const PROGRAM: &str = "codex";
pub const DISPLAY: &str = "Codex";
pub const INSTALL: &str = "npm i -g @openai/codex";
pub const TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// The grant an approval card gives Codex: write access to its folder for
/// the next run.
pub const GRANT_WRITE: &str = "codex:workspace-write";

/// How each permission level runs Codex. `codex exec` never stops to ask,
/// so the levels are sandboxes:
/// - Inside its folder: `workspace-write`: edits and commands inside its
///   folder; no network, nothing outside it.
/// - Ask first: `read-only`: it can look but not change. When a change is
///   blocked, Rookery shows a card; Allow re-runs once with write access.
/// - Act freely: `--approve-for-me`: Codex's own automatic review approves
///   or blocks each step, inside the workspace-write sandbox.
pub fn level_args(permission: Permission, write_granted: bool) -> Vec<String> {
    match (permission, write_granted) {
        (Permission::Full, _) => vec!["--approve-for-me".into()],
        // Codex's workspace-write also lets it write anywhere in /tmp and
        // $TMPDIR; "Inside its folder" means its folder only.
        (Permission::Workspace, _) | (Permission::Ask, true) => vec![
            "--sandbox".into(),
            "workspace-write".into(),
            "-c".into(),
            "sandbox_workspace_write.exclude_slash_tmp=true".into(),
            "-c".into(),
            "sandbox_workspace_write.exclude_tmpdir_env_var=true".into(),
        ],
        (Permission::Ask, false) => vec!["--sandbox".into(), "read-only".into()],
    }
}

/// The command-line arguments for one message. The message itself goes in
/// on stdin (the `-` at the end), so it can never be read as a flag.
pub fn args(
    permission: Permission,
    session: Option<&str>,
    grants: &[String],
    cwd: &std::path::Path,
) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "exec".into(),
        // Codex's own skill list: names only. The descriptions cost ~6.6k
        // tokens a turn; agents find skills with Rookery's find_skill.
        "-c".into(),
        "features.omit_skill_descriptions=true".into(),
        "--json".into(),
        "--skip-git-repo-check".into(),
        "-C".into(),
        cwd.display().to_string(),
    ];
    a.extend(level_args(
        permission,
        grants.iter().any(|g| g == GRANT_WRITE),
    ));
    // Codex would read a saved id that starts with `-` as a flag, so drop it.
    if let Some(id) = session.filter(|s| !s.is_empty() && !s.starts_with('-')) {
        a.push("resume".into());
        a.push(id.into());
    }
    a.push("-".into());
    a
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
        args: args(permission, session, grants, &cwd),
        // Temp files go in a folder inside its own, which it may write to.
        env: vec![("TMPDIR".into(), format!("{}/", cwd.join(".rookery-tmp").display()))],
        cwd,
        stdin: Some(prompt.to_string()),
        timeout: TIMEOUT,
        display: DISPLAY.into(),
        install_hint: INSTALL.into(),
    }
}

/// Give this run Rookery's own tools (messaging, memory) as `-c` overrides
/// right after `exec`. They're approved up front: they only reach Rookery.
pub fn add_bridge(spec: &mut RunSpec, bridge: &crate::bridge::ToolBridge) {
    let mut at = 1.min(spec.args.len());
    for o in bridge.codex_overrides() {
        spec.args.insert(at, "-c".into());
        spec.args.insert(at + 1, o);
        at += 2;
    }
}

#[derive(Default)]
pub struct Parser {
    failed: bool,
    /// A blocked change was already turned into a card this run.
    asked: bool,
    /// This run may already change files in its folder.
    can_write: bool,
    /// The last "Reconnecting..." Codex printed, while no turn has finished.
    retrying: Option<String>,
    /// A turn finished.
    completed: bool,
    /// Also report each call and its result for a project's record.
    proof: bool,
}

/// What a call to an add-on is called. Rookery's tools for reading files go
/// by the names Claude Code has for the same, so a project's record treats
/// them alike.
fn tool_name(server: &str, tool: &str) -> String {
    match (server == crate::bridge::SERVER_NAME, tool) {
        (true, "read_file") => "Read".into(),
        (true, "list_files") => "LS".into(),
        (true, "search_files") => "Grep".into(),
        _ if server.is_empty() => tool.to_string(),
        _ => format!("mcp__{server}__{tool}"),
    }
}

/// One finished item as a project records it: the call and what came back.
fn proof_of(item: &Value) -> Vec<EngineEvent> {
    let s = |k: &str| item.get(k).and_then(Value::as_str).unwrap_or("");
    let id = s("id").to_string();
    let bad = s("status") == "failed";
    let (what, detail, failed, text) = match s("type") {
        "command_execution" => ("Ran".to_string(), s("command").chars().take(1500).collect(), bad || item.get("exit_code").and_then(Value::as_i64).unwrap_or(0) != 0, s("aggregated_output").to_string()),
        "mcp_tool_call" => {
            let args = match item.get("arguments") {
                Some(Value::String(t)) => serde_json::from_str(t).unwrap_or(Value::Null),
                Some(a) => a.clone(),
                None => Value::Null,
            };
            let error = item.get("error").filter(|e| !e.is_null()).map(|e| e.get("message").and_then(Value::as_str).unwrap_or("failed").to_string());
            // as the tool gave it, so words quoted from it are found
            let text = error.clone().unwrap_or_else(|| match item.pointer("/result/content").and_then(Value::as_array) {
                Some(c) if c.iter().any(|p| p.get("text").is_some()) => c.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"),
                _ => item.get("result").map(|r| r.to_string()).unwrap_or_default(),
            });
            (tool_name(s("server"), s("tool")), super::call_detail(&args), bad || error.is_some(), text)
        }
        "file_change" => {
            let paths: Vec<&str> = item.get("changes").and_then(Value::as_array).map(|c| c.iter().filter_map(|c| c.get("path").and_then(Value::as_str)).collect()).unwrap_or_default();
            ("Edited".to_string(), paths.join(", "), bad, String::new())
        }
        _ => return Vec::new(),
    };
    vec![EngineEvent::Did { id: id.clone(), what, detail }, EngineEvent::Got { id, failed, text: super::both_ends(&text, super::PROOF_OUT) }]
}

/// Codex prints its retries as `error` lines ("Reconnecting... 2/5 (…)")
/// and carries on: those are progress, not the end of the run.
fn is_retry(msg: &str) -> bool {
    msg.trim_start().starts_with("Reconnecting")
}

/// Words a sandbox refusal leaves in a command's output.
fn looks_blocked(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("read-only file system")
        || t.contains("operation not permitted")
        || t.contains("permission denied")
        || t.contains("sandbox")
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

    /// A parser for one run. When the run may already write in its folder
    /// (Inside its folder, Act freely, or Ask first after Allow), a blocked
    /// step was outside what any card could grant, so it shows no card.
    pub fn for_run(can_write: bool) -> Parser {
        Parser { can_write, ..Parser::default() }
    }
}

fn message(v: &Value) -> String {
    v.get("message")
        .and_then(Value::as_str)
        .or_else(|| {
            v.get("error")
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
        })
        .unwrap_or("the run failed")
        .to_string()
}

impl LineParser for Parser {
    fn parse(&mut self, line: &str) -> Vec<EngineEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        match v.get("type").and_then(Value::as_str).unwrap_or("") {
            "thread.started" => {
                if let Some(id) = v.get("thread_id").and_then(Value::as_str) {
                    out.push(EngineEvent::Session(id.to_string()));
                }
            }
            "item.started" => {
                let item = v.get("item").unwrap_or(&Value::Null);
                if item.get("type").and_then(Value::as_str) == Some("mcp_tool_call") {
                    // A tool from an MCP server (Rookery's own, or the browser).
                    let server = item.get("server").and_then(Value::as_str).unwrap_or("");
                    let tool = item.get("tool").and_then(Value::as_str).unwrap_or("tool");
                    let args = match item.get("arguments") {
                        Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::Null),
                        Some(a) => a.clone(),
                        None => Value::Null,
                    };
                    if server == crate::bridge::SERVER_NAME && tool == "use_skill" {
                        let skill = args.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
                        out.push(EngineEvent::Tool { name: super::USED_SKILL.into(), detail: skill });
                        return out;
                    }
                    out.push(EngineEvent::Tool {
                        name: tool_name(server, tool),
                        detail: super::tool_detail(&args),
                    });
                }
                if item.get("type").and_then(Value::as_str) == Some("command_execution") {
                    let cmd = item.get("command").and_then(Value::as_str).unwrap_or("");
                    // Codex uses a skill by reading its SKILL.md
                    match super::skill_read_by(cmd) {
                        Some(skill) => out.push(EngineEvent::Tool { name: super::USED_SKILL.into(), detail: skill }),
                        None => out.push(EngineEvent::Tool {
                            name: "Ran".into(),
                            detail: cmd.chars().take(160).collect(),
                        }),
                    }
                }
            }
            "item.completed" => {
                let item = v.get("item").unwrap_or(&Value::Null);
                if self.proof {
                    out.extend(proof_of(item));
                }
                match item.get("type").and_then(Value::as_str) {
                    Some("command_execution") => {
                        let failed = item.get("exit_code").and_then(Value::as_i64).unwrap_or(0)
                            != 0
                            || item.get("status").and_then(Value::as_str) == Some("failed");
                        let output = item
                            .get("aggregated_output")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        out.push(EngineEvent::ToolResult { failed, text: output.chars().take(600).collect() });
                        // Refused before it ran (Codex's approval request
                        // failed): no exit code at all.
                        let refused = item.get("status").and_then(Value::as_str) == Some("failed")
                            && item.get("exit_code").is_none_or(Value::is_null);
                        if failed && (looks_blocked(output) || refused) && !self.asked && !self.can_write {
                            self.asked = true;
                            let cmd = item.get("command").and_then(Value::as_str).unwrap_or("");
                            out.push(EngineEvent::NeedsApproval {
                                action: "Let Codex change files in its folder".into(),
                                detail: format!(
                                    "Blocked: {}",
                                    cmd.chars().take(300).collect::<String>()
                                ),
                                grant: GRANT_WRITE.into(),
                            });
                        }
                    }
                    Some("mcp_tool_call") => {
                        let failed = item.get("status").and_then(Value::as_str) == Some("failed") || item.get("error").is_some_and(|e| !e.is_null());
                        let text = item.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).map(String::from).or_else(|| item.get("result").map(|r| r.to_string())).unwrap_or_default();
                        out.push(EngineEvent::ToolResult { failed, text: text.chars().take(600).collect() });
                    }
                    Some("agent_message") => {
                        if let Some(t) = item.get("text").and_then(Value::as_str) {
                            out.push(EngineEvent::Text(t.to_string()));
                        }
                    }
                    Some("file_change")
                        if item.get("status").and_then(Value::as_str) == Some("failed") =>
                    {
                        if !self.asked && !self.can_write {
                            self.asked = true;
                            out.push(EngineEvent::NeedsApproval {
                                action: "Let Codex change files in its folder".into(),
                                detail: "A file change was blocked.".into(),
                                grant: GRANT_WRITE.into(),
                            });
                        }
                    }
                    Some("file_change") => {
                        let paths: Vec<&str> = item
                            .get("changes")
                            .and_then(Value::as_array)
                            .map(|cs| {
                                cs.iter()
                                    .filter_map(|c| c.get("path").and_then(Value::as_str))
                                    .collect()
                            })
                            .unwrap_or_default();
                        out.push(EngineEvent::Tool {
                            name: "Edited".into(),
                            detail: paths.join(", "),
                        });
                    }
                    Some("error") => {
                        out.push(EngineEvent::Denied(message(item)));
                    }
                    _ => {}
                }
            }
            "turn.completed" => {
                self.completed = true;
                self.retrying = None;
                if let Some(u) = v.get("usage") {
                    let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
                    let total = n("input_tokens") + n("output_tokens");
                    if total > 0 {
                        out.push(EngineEvent::Usage(total.min(u32::MAX as u64) as u32));
                        // OpenAI counts cached tokens inside input_tokens
                        let cached = n("cached_input_tokens").min(n("input_tokens"));
                        out.push(EngineEvent::Spend(super::Spend {
                            model: String::new(),
                            input: n("input_tokens") - cached,
                            cached,
                            cache_write: 0,
                            output: n("output_tokens"),
                            cost_usd: None,
                        }));
                    }
                }
            }
            "error" if is_retry(&message(&v)) => {
                self.retrying = Some(message(&v));
            }
            "turn.failed" | "error" => {
                self.failed = true;
                out.push(EngineEvent::Error(super::explain(DISPLAY, &message(&v))));
            }
            _ => {}
        }
        out
    }

    fn finish(&mut self, code: Option<i32>) -> Vec<EngineEvent> {
        if self.failed {
            return Vec::new();
        }
        // it ended while still reconnecting, with no turn finished
        if let Some(why) = self.retrying.take().filter(|_| !self.completed) {
            return vec![EngineEvent::Error(super::explain(DISPLAY, &why))];
        }
        if code == Some(0) {
            return vec![EngineEvent::Done];
        }
        // Let the runner report the exit code and what Codex printed.
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../../tests/samples/codex.jsonl");

    fn parse_all(text: &str, code: Option<i32>) -> Vec<EngineEvent> {
        let mut p = Parser::new();
        let mut v: Vec<EngineEvent> = text.lines().flat_map(|l| p.parse(l)).collect();
        v.extend(p.finish(code));
        v
    }

    // Lines from a real `codex exec --json` run whose connection dropped
    // (2026-12-23): Codex says "Reconnecting..." as `error` lines and goes on.
    const RETRIES: &str = r#"{"type":"thread.started","thread_id":"t1"}
{"type":"turn.started"}
{"type":"error","message":"Reconnecting... 2/5 (stream disconnected before completion: Connection refused (os error 61))"}
{"type":"error","message":"Reconnecting... 3/5 (stream disconnected before completion: Connection refused (os error 61))"}
{"type":"item.completed","item":{"id":"item_0","type":"error","message":"Falling back from WebSockets to HTTPS transport. stream disconnected before completion: Connection refused (os error 61)"}}
{"type":"error","message":"Reconnecting... waiting for network (Connection failed: error sending request)"}"#;

    #[test]
    fn reconnect_lines_are_progress_and_a_real_failure_still_fails() {
        let errors = |v: &[EngineEvent]| v.iter().filter(|e| matches!(e, EngineEvent::Error(_))).count();
        // the connection came back and the turn finished
        let ok = format!("{RETRIES}\n{}\n{}", r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"hi"}}"#, r#"{"type":"turn.completed","usage":{"input_tokens":10,"cached_input_tokens":0,"output_tokens":2}}"#);
        let v = parse_all(&ok, Some(0));
        assert_eq!(errors(&v), 0, "{v:?}");
        assert!(v.contains(&EngineEvent::Text("hi".into())) && v.last() == Some(&EngineEvent::Done), "{v:?}");
        // it gave up: the turn failed
        let failed = format!("{RETRIES}\n{}", r#"{"type":"turn.failed","error":{"message":"stream disconnected before completion: Connection refused (os error 61)"}}"#);
        let v = parse_all(&failed, Some(1));
        assert_eq!(errors(&v), 1, "{v:?}");
        assert!(!v.contains(&EngineEvent::Done));
        // a plain error (not a retry) still ends the run
        let quota = r#"{"type":"turn.started"}
{"type":"error","message":"Quota exceeded. Check your plan and billing details."}"#;
        assert_eq!(errors(&parse_all(quota, Some(1))), 1);
        // it stopped while still reconnecting, with no finished turn: not done
        let v = parse_all(RETRIES, Some(0));
        assert_eq!(errors(&v), 1, "{v:?}");
        assert!(!v.contains(&EngineEvent::Done));
    }

    #[test]
    fn the_sample_becomes_the_expected_events() {
        assert_eq!(
            parse_all(SAMPLE, Some(0)),
            vec![
                EngineEvent::Session("0199a213-81c0-7800-8aa1-bbab2a035a53".into()),
                EngineEvent::Tool {
                    name: "Ran".into(),
                    detail: "bash -lc ls".into()
                },
                EngineEvent::ToolResult { failed: false, text: "docs\nsdk\n".into() },
                EngineEvent::Tool {
                    name: "Edited".into(),
                    detail: "hello.md".into()
                },
                EngineEvent::Text("Repo contains docs, sdk, and examples directories.".into()),
                EngineEvent::Usage(26_010),
                EngineEvent::Spend(crate::engines::Spend { model: String::new(), input: 315, cached: 24_448, cache_write: 0, output: 1_247, cost_usd: None }),
                EngineEvent::Done,
            ]
        );
    }

    #[test]
    fn a_failed_turn_is_one_error_and_no_done() {
        let lines = r#"{"type":"turn.failed","error":{"message":"You've hit your usage limit."}}"#;
        let evs = parse_all(lines, Some(1));
        assert_eq!(evs.len(), 1);
        assert!(matches!(&evs[0], EngineEvent::Error(m) if m.contains("usage limit")));
    }

    #[test]
    fn args_put_options_before_resume_and_the_message_on_stdin() {
        let dir = std::path::Path::new("/tmp/agent");
        let a = args(Permission::Ask, Some("t-1"), &[], dir).join(" ");
        assert_eq!(
            a,
            "exec -c features.omit_skill_descriptions=true --json --skip-git-repo-check -C /tmp/agent --sandbox read-only resume t-1 -"
        );
        let s = spec(
            "--help; rm -rf ~",
            Permission::Workspace,
            None,
            &[],
            dir.to_path_buf(),
        );
        assert_eq!(s.args.last().map(String::as_str), Some("-"));
        assert!(!s.args.iter().any(|x| x.contains("rm -rf")));
        assert_eq!(s.stdin.as_deref(), Some("--help; rm -rf ~"));
        assert!(s.args.join(" ").contains("--sandbox workspace-write"));
    }

    #[test]
    fn a_saved_session_is_never_read_as_a_flag() {
        let dir = std::path::Path::new("/tmp/agent");
        let flag = "--dangerously-bypass-approvals-and-sandbox";
        assert_eq!(args(Permission::Ask, Some(flag), &[], dir), args(Permission::Ask, None, &[], dir));
    }

    #[test]
    fn each_level_maps_to_one_sandbox_and_never_bypasses() {
        let dir = std::path::Path::new("/tmp/agent");
        let w = args(Permission::Workspace, None, &[], dir).join(" ");
        let k = args(Permission::Ask, None, &[], dir).join(" ");
        let f = args(Permission::Full, None, &[], dir).join(" ");
        assert!(w.contains("--sandbox workspace-write"));
        assert!(k.contains("--sandbox read-only"));
        assert!(f.contains("--approve-for-me"));
        for a in [w, k, f] {
            assert!(
                !a.contains("danger-full-access") && !a.contains("dangerously"),
                "{a}"
            );
        }
        let granted = args(Permission::Ask, None, &[GRANT_WRITE.into()], dir).join(" ");
        assert!(granted.contains("--sandbox workspace-write"));
    }

    #[test]
    fn a_blocked_write_becomes_one_approval_card() {
        let lines = [
            r#"{"type":"item.completed","item":{"type":"command_execution","command":"touch a","aggregated_output":"touch: a: Read-only file system","exit_code":1,"status":"failed"}}"#,
            r#"{"type":"item.completed","item":{"type":"command_execution","command":"touch b","aggregated_output":"touch: b: Read-only file system","exit_code":1,"status":"failed"}}"#,
            r#"{"type":"item.completed","item":{"type":"command_execution","command":"false","aggregated_output":"","exit_code":1,"status":"failed"}}"#,
        ]
        .join("\n");
        let evs = parse_all(&lines, Some(0));
        let cards: Vec<_> = evs
            .iter()
            .filter(|e| matches!(e, EngineEvent::NeedsApproval { .. }))
            .collect();
        assert_eq!(cards.len(), 1);
        assert!(
            matches!(cards[0], EngineEvent::NeedsApproval { grant, detail, .. } if grant == GRANT_WRITE && detail.contains("touch a"))
        );
    }

    #[test]
    fn a_command_refused_before_it_ran_becomes_a_card_only_at_ask_first() {
        // Codex 0.177 asks for approval in read-only, the request fails and
        // the command never runs: no exit code, no output.
        let line = r#"{"type":"item.completed","item":{"type":"command_execution","command":"touch made.txt","aggregated_output":"","exit_code":null,"status":"failed"}}"#;
        let cards = |mut p: Parser| p.parse(line).into_iter().filter(|e| matches!(e, EngineEvent::NeedsApproval { .. })).count();
        assert_eq!(cards(Parser::for_run(false)), 1, "Ask first: the person is asked");
        assert_eq!(cards(Parser::for_run(true)), 0, "already allowed to write: a card would grant nothing");
        // A blocked write outside the folder at Inside its folder: no card either.
        let outside = r#"{"type":"item.completed","item":{"type":"command_execution","command":"touch ../x","aggregated_output":"touch: ../x: Operation not permitted","exit_code":1,"status":"failed"}}"#;
        assert!(Parser::for_run(true).parse(outside).iter().all(|e| !matches!(e, EngineEvent::NeedsApproval { .. })));
    }

    #[test]
    fn inside_its_folder_cannot_write_to_shared_temp_folders() {
        let dir = std::path::Path::new("/Users/x/agent");
        for a in [args(Permission::Workspace, None, &[], dir), args(Permission::Ask, None, &[GRANT_WRITE.into()], dir)] {
            let a = a.join(" ");
            assert!(a.contains("sandbox_workspace_write.exclude_slash_tmp=true"), "{a}");
            assert!(a.contains("sandbox_workspace_write.exclude_tmpdir_env_var=true"), "{a}");
        }
        // Temp files still work: they go in a folder inside its own.
        let s = spec("hi", Permission::Workspace, None, &[], dir.into());
        assert!(s.env.iter().any(|(k, v)| k == "TMPDIR" && v.starts_with("/Users/x/agent/")), "{:?}", s.env);
    }

    #[test]
    fn a_commands_result_is_read_failed_or_not() {
        let mut p = Parser::for_run(true);
        let ev = p.parse(r#"{"type":"item.completed","item":{"id":"i2","type":"command_execution","command":"pytest -q","aggregated_output":"1 failed","exit_code":1,"status":"failed"}}"#);
        assert!(ev.contains(&EngineEvent::ToolResult { failed: true, text: "1 failed".into() }), "{ev:?}");
        let ev = p.parse(r#"{"type":"item.completed","item":{"id":"i3","type":"command_execution","command":"ls","aggregated_output":"a b","exit_code":0,"status":"completed"}}"#);
        assert!(ev.contains(&EngineEvent::ToolResult { failed: false, text: "a b".into() }));
    }

    #[test]
    fn an_mcp_tool_call_shows_who_it_went_to() {
        let mut p = Parser::new();
        let ev = p.parse(r#"{"type":"item.started","item":{"id":"i1","type":"mcp_tool_call","server":"rookery","tool":"message_agent","arguments":{"to":"marrow","message":"hi"},"status":"in_progress"}}"#);
        assert!(matches!(&ev[..], [EngineEvent::Tool { name, detail }] if name == "mcp__rookery__message_agent" && detail == "\u{2192} @marrow"), "{ev:?}");
    }
}
