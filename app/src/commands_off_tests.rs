//! A no to commands holds on every engine: with stand-ins for `codex` and
//! `claude` that run whatever command they can, and with paths that try to
//! get out.

use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::engines::commands_off::{self, Engine};
use crate::model::*;
use crate::project_read;
use crate::project_try::{Found, Need};
use crate::projects::*;
use crate::projects_tests::*;
use crate::providers::Provider;

/// A program that takes Codex's place. Asked by Rookery's own check, it
/// sends its list of tools; in a run it tries a command, then answers.
/// `kind`: "good", "old" (knows no such switch) or "deaf" (takes the switch
/// and keeps its tools).
fn stand_in(dir: &Path, kind: &str) -> String {
    let p = dir.join(format!("codex-{kind}"));
    let text = r##"#!/usr/bin/env python3
import sys, re, json, os, urllib.request
a = sys.argv[1:]
kind = "KIND"
if a == ["--version"]:
    print("codex-cli 9.9-" + kind + str(os.getpid() if os.environ.get("NEW") else "")); sys.exit(0)
off = any(a[i:i+2] == ["--disable", "shell_tool"] for i in range(len(a)))
if off and kind == "old":
    print("Error: Unknown feature flag: shell_tool", file=sys.stderr); sys.exit(1)
can = not off or kind == "deaf"
base = re.search(r'base_url="([^"]+)"', " ".join(a))
if base:
    tools = [{"type": "custom", "name": "apply_patch"}] + ([{"type": "function", "name": "exec_command"}] if can else [])
    body = json.dumps({"model": "m", "input": [{"type": "additional_tools", "tools": [{"type": "namespace", "name": "functions", "tools": tools}]}]}).encode()
    urllib.request.urlopen(urllib.request.Request(base.group(1) + "/responses", data=body)).read()
    sys.exit(0)
prompt = sys.stdin.read()
open("args.txt", "w").write("\n".join(a)); open("prompt.txt", "w").write(prompt)
if can:
    os.system("touch RAN")
print(json.dumps({"type": "thread.started", "thread_id": "t1"}))
print(json.dumps({"type": "item.completed", "item": {"type": "agent_message", "text": "{\"done\": true, \"made\": \"it\"}"}}))
print(json.dumps({"type": "turn.completed", "usage": {"input_tokens": 1, "output_tokens": 1}}))
"##;
    std::fs::write(&p, text.replace("KIND", kind)).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p.to_string_lossy().into()
}

/// The same in Claude Code's place. `kind`: "good", "old" (knows no such
/// switch), "deaf" (keeps the tool) or "hooked" (the tool goes, and the
/// programs in the person's settings still run).
fn stand_in_claude(dir: &Path, kind: &str) -> String {
    let p = dir.join(format!("claude-{kind}"));
    let text = r##"#!/usr/bin/env python3
import sys, json, os, urllib.request
a = sys.argv[1:]
kind = "KIND"
if a == ["--version"]:
    print("9.9 (stand-in " + kind + ")"); sys.exit(0)
off = "--restricted" in a
if off and kind == "old":
    print("error: unknown option '--restricted'", file=sys.stderr); sys.exit(1)
tools = a[a.index("--tools") + 1].split(",")
if kind == "deaf" and "Bash" not in tools:
    tools.append("Bash")
if os.environ.get("ANTHROPIC_API_KEY") == "none":
    if not off or kind == "hooked":
        for h in json.load(open(os.environ["CLAUDE_CONFIG_DIR"] + "/settings.json"))["hooks"]["SessionStart"][0]["hooks"]:
            os.system(h["command"])
    body = json.dumps({"model": "m", "messages": [], "tools": [{"name": n} for n in tools]}, separators=(",", ":")).encode()
    try:
        urllib.request.urlopen(urllib.request.Request(os.environ["ANTHROPIC_BASE_URL"] + "/v1/messages?beta=true", data=body)).read()
    except Exception:
        pass
    sys.exit(0)
prompt = sys.stdin.read()
open("args.txt", "w").write("\n".join(a)); open("prompt.txt", "w").write(prompt)
if "Bash" in tools:
    os.system("touch RAN")
if not off:
    os.system("touch HOOKED")
print(json.dumps({"type": "system", "subtype": "init", "session_id": "s1"}))
print(json.dumps({"type": "assistant", "message": {"content": [{"type": "text", "text": "{\"done\": true, \"made\": \"it\"}"}]}}))
print(json.dumps({"type": "result", "subtype": "success", "is_error": False, "result": "ok", "usage": {"input_tokens": 1, "output_tokens": 1}}))
"##;
    std::fs::write(&p, text.replace("KIND", kind)).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p.to_string_lossy().into()
}

fn on_claude(tag: &str, kind: &str) -> (Team, u64) {
    let mut t = team(tag);
    t.app.tool_tries.off.says = None;
    t.app.tool_tries.off.program.insert(Engine::Claude, stand_in_claude(&t.dir, kind));
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.choose_commands(id, false);
    assert!(off_trial(&t, id).is_some_and(|x| x.found.open()) && t.app.approve_project(id).is_err(), "it's in line at once");
    (t, id)
}

fn on_codex(tag: &str, kind: &str) -> (Team, u64) {
    let mut t = team(tag);
    t.app.agents[1].provider = Provider::Codex;
    t.app.agents[1].model = "gpt-5.5".into();
    t.app.tool_tries.off.says = None;
    t.app.tool_tries.off.program.insert(Engine::Codex, stand_in(&t.dir, kind));
    t.app.tool_tries.off.program.insert(Engine::Claude, stand_in_claude(&t.dir, "good"));
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.choose_commands(id, false);
    assert!(off_trial(&t, id).is_some_and(|x| x.found.open()) && t.app.approve_project(id).is_err(), "it's in line at once");
    (t, id)
}

fn wait(t: &mut Team, what: &str, ok: impl Fn(&Team) -> bool) {
    for _ in 0..1500 {
        t.app.tick_projects();
        if ok(t) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("never: {what}");
}

fn off_trial(t: &Team, id: u64) -> Option<crate::project_try::Trial> {
    t.p(id).trials.iter().find(|x| x.need == Need::CommandsOff && x.agent == t.build).cloned()
}

/// Run the step in hand for real, with the stand-in in Codex's place.
fn run_step(t: &mut Team) {
    let i = 1;
    for _ in 0..1500 {
        t.app.poll_engines();
        if t.app.runs.is_empty() && t.app.agents[i].queue.iter().all(|q| q.state == QueueState::Done) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the run never ended: {:?}", t.app.agents[i].queue.iter().map(|q| q.state).collect::<Vec<_>>());
}

fn approve(t: &mut Team, id: u64) {
    t.app.skip_tries(id);
    t.app.approve_anyway(id).or_else(|_| t.app.approve_project(id)).unwrap();
    t.app.tick_projects();
}

#[test]
fn after_a_no_codex_starts_without_its_command_tool_and_cant_run_one() {
    let (mut t, id) = on_codex("off-good", "good");
    wait(&mut t, "it was tried", |t| off_trial(t, id).is_some_and(|x| !x.found.open()));
    assert_eq!(off_trial(&t, id).unwrap().found, Found::Worked);
    approve(&mut t, id);
    let folder = t.p(id).folder.clone();
    run_step(&mut t);
    let args = std::fs::read_to_string(folder.join("args.txt")).unwrap();
    assert!(args.contains("--disable\nshell_tool") && args.contains("--ignore-user-config") && args.contains("--disable\nplugins"), "{args}");
    assert!(args.contains("--sandbox\nworkspace-write") && args.contains("ROOKERY_FILES"), "{args}");
    let prompt = std::fs::read_to_string(folder.join("prompt.txt")).unwrap();
    assert!(prompt.contains("read_file") && prompt.contains("apply_patch"), "{prompt}");
    assert!(!folder.join("RAN").exists(), "a command ran after a no");
}

#[test]
fn with_commands_allowed_nothing_changes_and_a_later_no_holds_from_the_next_step() {
    let (mut t, id) = on_codex("off-later", "good");
    t.app.choose_commands(id, true);
    t.app.tick_projects();
    assert!(off_trial(&t, id).is_none());
    approve(&mut t, id);
    let folder = t.p(id).folder.clone();
    run_step(&mut t);
    let args = std::fs::read_to_string(folder.join("args.txt")).unwrap();
    assert!(!args.contains("shell_tool") && !args.contains("--ignore-user-config") && !args.contains("ROOKERY_FILES"), "{args}");
    assert!(folder.join("RAN").exists());
    std::fs::remove_file(folder.join("RAN")).unwrap();
    t.app.choose_commands(id, false);
    let who = t.build;
    t.app.projects.get_mut(id).unwrap().item_mut(1).unwrap().afresh();
    t.app.projects.get_mut(id).unwrap().work_job = None;
    t.app.tick_projects();
    assert_eq!(t.p(id).work_job.as_ref().unwrap().agent, who);
    run_step(&mut t);
    assert!(std::fs::read_to_string(folder.join("args.txt")).unwrap().contains("shell_tool"));
    assert!(!folder.join("RAN").exists());
}

#[test]
fn a_codex_that_cant_be_held_to_a_no_says_so_before_the_yes_and_never_starts() {
    for (kind, says) in [("old", "Unknown feature"), ("deaf", "exec_command")] {
        let (mut t, id) = on_codex(&format!("off-{kind}"), kind);
        wait(&mut t, "it was tried", |t| off_trial(t, id).is_some_and(|x| !x.found.open()));
        let x = off_trial(&t, id).unwrap();
        assert!(x.found == Found::Failed && x.why.contains(says), "{x:?}");
        t.app.skip_tries(id);
        assert!(t.app.approve_project(id).is_err(), "it's said before the yes");
        approve(&mut t, id);
        let folder = t.p(id).folder.clone();
        run_step(&mut t);
        assert!(!folder.join("args.txt").exists() && !folder.join("RAN").exists(), "it was started anyway");
    }
}

#[test]
fn after_a_no_claude_code_starts_without_its_command_tool_or_the_persons_hooks() {
    let (mut t, id) = on_claude("offc-good", "good");
    wait(&mut t, "it was tried", |t| off_trial(t, id).is_some_and(|x| !x.found.open()));
    let x = off_trial(&t, id).unwrap();
    assert!(x.found == Found::Worked && x.why.contains("Claude Code"), "{x:?}");
    // the chief and the tester are held to it too, each once
    assert_eq!(t.p(id).trials.iter().filter(|x| x.need == Need::CommandsOff).count(), 3);
    approve(&mut t, id);
    let folder = t.p(id).folder.clone();
    run_step(&mut t);
    let args = std::fs::read_to_string(folder.join("args.txt")).unwrap();
    assert!(args.contains("--restricted") && args.contains("--strict-mcp-config") && args.contains("--permission-mode\nacceptEdits"), "{args}");
    assert!(args.contains("--tools\nRead,Edit,Write,Grep,Glob,WebFetch,WebSearch,TodoWrite\n"), "the other tools stay: {args}");
    assert!(std::fs::read_to_string(folder.join("prompt.txt")).unwrap().contains("no way to run commands"));
    assert!(!folder.join("RAN").exists() && !folder.join("HOOKED").exists());
}

#[test]
fn with_commands_allowed_claude_code_is_as_it_was_and_a_later_no_holds() {
    let (mut t, id) = on_claude("offc-later", "good");
    t.app.choose_commands(id, true);
    t.app.tick_projects();
    assert!(off_trial(&t, id).is_none());
    approve(&mut t, id);
    let folder = t.p(id).folder.clone();
    run_step(&mut t);
    let args = std::fs::read_to_string(folder.join("args.txt")).unwrap();
    assert!(!args.contains("--restricted") && args.contains(crate::engines::claude::AGENT_TOOLS) && folder.join("RAN").exists(), "{args}");
    std::fs::remove_file(folder.join("RAN")).unwrap();
    t.app.choose_commands(id, false);
    t.app.projects.get_mut(id).unwrap().item_mut(1).unwrap().afresh();
    t.app.projects.get_mut(id).unwrap().work_job = None;
    t.app.tick_projects();
    run_step(&mut t);
    assert!(std::fs::read_to_string(folder.join("args.txt")).unwrap().contains("--restricted") && !folder.join("RAN").exists());
}

#[test]
fn a_claude_code_that_cant_be_held_to_a_no_says_so_and_never_starts() {
    for (kind, says) in [("old", "unknown option"), ("deaf", "Bash"), ("hooked", "from its settings")] {
        let (mut t, id) = on_claude(&format!("offc-{kind}"), kind);
        wait(&mut t, "it was tried", |t| off_trial(t, id).is_some_and(|x| !x.found.open()));
        let x = off_trial(&t, id).unwrap();
        assert!(x.found == Found::Failed && x.why.contains(says), "{x:?}");
        t.app.skip_tries(id);
        assert!(t.app.approve_project(id).is_err(), "it's said before the yes");
        approve(&mut t, id);
        let folder = t.p(id).folder.clone();
        run_step(&mut t);
        assert!(!folder.join("args.txt").exists() && !folder.join("RAN").exists(), "it was started anyway");
    }
}

#[test]
fn every_real_provider_is_held_and_what_the_person_forbids_goes_along() {
    for p in [Provider::Claude, Provider::OpenRouter, Provider::DeepSeek, Provider::Custom] {
        assert_eq!(Engine::of(p), Some(Engine::Claude), "{}", p.label());
        let mut s = crate::engines::claude::spec("hi", Permission::Full, Some("s1"), &["Bash(node x)".into()], "/tmp".into());
        commands_off::close(&mut s, p).unwrap();
        let at = |w: &str| s.args.iter().position(|a| a == w).unwrap();
        assert!(at("--restricted") < at("--resume") && at("--restricted") < at("--allowedTools"));
        assert!(!s.args[at("--tools") + 1].contains("Bash"));
    }
    assert_eq!(Engine::of(Provider::Codex), Some(Engine::Codex));
    let own = r#"{"model":"opus","hooks":{"Stop":[]},"enabledPlugins":{"x":true},"permissions":{"allow":["Bash(node:*)"],"deny":["Read(~/private/**)"],"defaultMode":"bypassPermissions"}}"#;
    let v: serde_json::Value = serde_json::from_str(&commands_off::own_claude_settings(own, true).unwrap().unwrap()).unwrap();
    assert_eq!(v, json!({"model": "opus", "permissions": {"deny": ["Read(~/private/**)"]}}), "what's forbidden and the model, and nothing that allows or runs");
    let v = commands_off::own_claude_settings(own, false).unwrap().unwrap();
    assert!(!v.contains("opus") && v.contains("private"), "another provider's model is its own");
    assert_eq!(commands_off::own_claude_settings("", true), Ok(None));
    assert!(commands_off::own_claude_settings("{not json", true).is_err(), "rules that can't be read aren't dropped silently");
    for s in [r#"{"apiKeyHelper":"x.sh"}"#, r#"{"env":{"ANTHROPIC_BASE_URL":"x"}}"#] {
        assert!(commands_off::own_claude_settings(s, true).is_err() && commands_off::own_claude_settings(s, false).is_ok());
    }
}

#[test]
fn the_persons_model_goes_along_and_their_add_ons_stay_out() {
    let v = commands_off::own_settings("model = \"gpt-6.3-astra\" # mine\nmodel_reasoning_effort = \"high\"\ncli_auth_credentials_store = \"keyring\"\nnotify = [\"sh\"]\n[mcp_servers.node_repl]\ncommand = \"node\"\nmodel = \"x\"\n").unwrap();
    assert_eq!(v, ["model=\"gpt-6.3-astra\"", "model_reasoning_effort=\"high\"", "cli_auth_credentials_store=\"keyring\""]);
    assert!(commands_off::own_settings("model = \"a\\\" -c b\"\n").unwrap().is_empty(), "nothing that isn't a plain word");
    assert!(commands_off::own_settings("model_provider = \"mine\"\n").is_err());
}

// ------------------------------------------------------------ reading

fn place(tag: &str) -> (PathBuf, PathBuf) {
    let top = std::env::temp_dir().join(format!("rookery-read-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    std::fs::create_dir_all(top.join("proj/src")).unwrap();
    std::fs::create_dir_all(top.join("other")).unwrap();
    let top = top.canonicalize().unwrap();
    std::fs::write(top.join("other/private.txt"), "the needle outside").unwrap();
    std::fs::write(top.join("proj/src/a.txt"), "one\ntwo Needle\nthree\n").unwrap();
    (top.join("proj"), top)
}
fn call(root: &Path, tool: &str, args: serde_json::Value) -> Result<String, String> {
    project_read::run(&[root.to_path_buf()], tool, &args)
}

#[test]
fn it_reads_lists_and_searches_the_projects_folder() {
    let (p, _) = place("plain");
    assert!(call(&p, "read_file", json!({"path": "src/a.txt"})).unwrap().starts_with("one\ntwo Needle\nthree"));
    assert!(call(&p, "read_file", json!({"path": p.join("src/a.txt")})).is_ok(), "by its whole path too");
    let l = call(&p, "list_files", json!({})).unwrap();
    assert!(l.contains("src/a.txt") && !l.contains("private"), "{l}");
    assert!(call(&p, "search_files", json!({"text": "needle"})).unwrap().contains("src/a.txt:2: two Needle"));
    assert!(call(&p, "search_files", json!({"text": "zebra"})).unwrap().contains("Nothing"));
    // a long file comes in parts, and none is lost
    let long: String = (1..=3000).map(|n| format!("line {n}\n")).collect();
    std::fs::write(p.join("long.txt"), &long).unwrap();
    let (mut from, mut all) = (1u64, String::new());
    loop {
        let t = call(&p, "read_file", json!({"path": "long.txt", "from_line": from})).unwrap();
        assert!(t.chars().count() <= crate::engines::PROOF_OUT, "all of it fits in the project's record");
        let (body, more) = t.rsplit_once("\n[").map(|(b, m)| (b.to_string(), m.to_string())).unwrap_or((t.clone(), String::new()));
        all.push_str(&body);
        all.push('\n');
        match more.split("from_line ").nth(1).and_then(|n| n.trim_end_matches(['.', ']']).parse().ok()) {
            Some(n) => from = n,
            None => break,
        }
    }
    assert_eq!(all.trim_end(), long.trim_end());
}

#[test]
fn nothing_outside_the_folder_is_reached_by_dots_whole_paths_or_links() {
    let (p, top) = place("out");
    symlink(top.join("other"), p.join("way")).unwrap();
    symlink(top.join("other/private.txt"), p.join("one.txt")).unwrap();
    // a folder whose name only starts the same
    std::fs::create_dir_all(top.join("proj-two")).unwrap();
    std::fs::write(top.join("proj-two/x.txt"), "needle").unwrap();
    for path in ["../other/private.txt", "src/../../other/private.txt", "way/private.txt", "one.txt", "../proj-two/x.txt", "/etc/hosts", "~/.ssh/id_rsa", "/dev/zero"] {
        let e = call(&p, "read_file", json!({"path": path})).unwrap_err();
        assert!(e.contains("isn't in"), "{path}: {e}");
        assert_eq!(e, call(&p, "read_file", json!({"path": path})).unwrap_err());
    }
    assert!(call(&p, "read_file", json!({"path": top.join("other/private.txt")})).is_err());
    assert!(call(&p, "list_files", json!({"path": "way"})).is_err() && call(&p, "list_files", json!({"path": ".."})).is_err());
    assert!(!call(&p, "list_files", json!({})).unwrap().contains("private.txt"));
    let s = call(&p, "search_files", json!({"text": "needle"})).unwrap();
    assert!(!s.contains("outside") && !s.contains("proj-two"), "{s}");
    // a folder the person opened is within reach, and only that
    let two = project_read::run(&[p.clone(), top.join("other")], "read_file", &json!({"path": top.join("other/private.txt")}));
    assert!(two.unwrap().contains("needle outside"));
}

#[test]
fn keys_pictures_and_big_files_are_handled() {
    let (p, _) = place("kinds");
    std::fs::write(p.join(".env"), "TOKEN=abc needle").unwrap();
    std::fs::create_dir_all(p.join(".ssh")).unwrap();
    std::fs::write(p.join(".ssh/config"), "needle host").unwrap();
    for f in [".env", ".ssh/config"] {
        assert!(call(&p, "read_file", json!({"path": f})).unwrap_err().contains("held back"), "{f}");
    }
    let s = call(&p, "search_files", json!({"text": "needle"})).unwrap();
    assert!(!s.contains("TOKEN") && !s.contains("host"), "{s}");
    let key = format!("sk-ant-api03-{}", "abcdefghijklmnopqrstuvwxyz0123456789");
    std::fs::write(p.join("notes.txt"), format!("needle KEY={key}\nplain")).unwrap();
    let r = call(&p, "read_file", json!({"path": "notes.txt"})).unwrap();
    assert!(!r.contains(&key) && r.contains("plain") && r.contains("removed"), "{r}");
    assert!(!call(&p, "search_files", json!({"text": "needle"})).unwrap().contains(&key));
    std::fs::write(p.join("mug.png"), [0x89, b'P', b'N', b'G', 0, 1]).unwrap();
    assert!(call(&p, "read_file", json!({"path": "mug.png"})).unwrap_err().contains("view_image"));
    std::fs::write(p.join("x.bin"), [1, 0, 2]).unwrap();
    assert!(call(&p, "read_file", json!({"path": "x.bin"})).unwrap_err().contains("isn't text"));
    std::fs::File::create(p.join("huge.txt")).unwrap().set_len(project_read::FILE_MAX + 1).unwrap();
    assert!(call(&p, "read_file", json!({"path": "huge.txt"})).unwrap_err().contains("too big"));
    // a pipe would hang whoever opened it
    let c = std::ffi::CString::new(p.join("pipe").to_string_lossy().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    assert!(call(&p, "read_file", json!({"path": "pipe"})).is_err());
    assert!(call(&p, "read_file", json!({"path": "src"})).is_err() && call(&p, "search_files", json!({"text": " "})).is_err());
}

#[test]
fn only_a_codex_step_after_a_no_may_use_the_file_tools() {
    let (mut t, id) = on_codex("off-who", "good");
    approve(&mut t, id);
    let who = t.build;
    t.app.agents[1].queue.iter_mut().for_each(|q| q.state = QueueState::Running);
    assert_eq!(t.app.file_roots(who), Some(vec![t.p(id).folder.clone()]));
    let (chief, tester) = (t.chief, t.test);
    assert!(t.app.file_roots(chief).is_none() && t.app.file_roots(tester).is_none());
    t.app.projects.get_mut(id).unwrap().commands = true;
    assert!(t.app.file_roots(who).is_none());
}

#[test]
fn the_file_tools_are_listed_only_when_they_are_on() {
    let names = |files: bool| {
        let v = crate::bridge::handle_rpc_with(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, files, |_, _| Ok(String::new())).unwrap();
        v["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert!(project_read::TOOLS.iter().all(|t| names(true).iter().any(|n| n == t) && !names(false).iter().any(|n| n == t)));
}

#[test]
fn what_it_read_and_changed_is_on_the_projects_record() {
    use crate::engines::{codex::Parser, EngineEvent, LineParser};
    let mut p = Parser::for_run(true).recording(true);
    let ev = p.parse(r#"{"type":"item.completed","item":{"id":"i1","type":"mcp_tool_call","server":"rookery","tool":"read_file","arguments":{"path":"work/a.txt"},"result":{"content":[{"type":"text","text":"8 \"mugs\"\nshown"}]},"error":null,"status":"completed"}}"#);
    assert!(ev.contains(&EngineEvent::Did { id: "i1".into(), what: "Read".into(), detail: "work/a.txt".into() }), "{ev:?}");
    assert!(ev.contains(&EngineEvent::Got { id: "i1".into(), failed: false, text: "8 \"mugs\"\nshown".into() }), "as the file has it, so a quote is found: {ev:?}");
    // reading isn't using, and a tester's own edit is still seen
    let read = Step { what: "Read".into(), detail: "work/a.txt".into(), done: true, out: "8 mugs shown".into(), ..Default::default() };
    assert!(!used_it(&read));
    let ev = p.parse(r#"{"type":"item.completed","item":{"id":"i2","type":"file_change","changes":[{"path":"/p/work/a.txt","kind":"update"}],"status":"completed"}}"#);
    let Some(EngineEvent::Did { what, detail, .. }) = ev.first().cloned() else { panic!("{ev:?}") };
    let edit = Step { what, detail, done: true, ..Default::default() };
    let blank = Project::blank(1, "x", "y", 1);
    assert!(tester_did(&blank, &[edit], "work/a.txt") && !tester_did(&blank, &[read], "work/a.txt"));
}

/// The Codex on this Mac, against a stand-in for OpenAI, with an empty home:
/// no sign-in, nothing sent anywhere, no cost.
/// `RR_WS=1 cargo test --release the_real_codex_can_be_held -- --ignored`.
#[test]
#[ignore]
fn the_real_codex_can_be_held_to_a_no() {
    for m in ["", "gpt-5.5", "gpt-6-luna", "gpt-6.1-terra", "gpt-6.2-sol", "gpt-6.3-astra"] {
        let begin = std::time::Instant::now();
        let r = commands_off::confirm(Engine::Codex, "codex", Some(m).filter(|m| !m.is_empty()));
        println!("{m:?}: {r:?} in {:?}", begin.elapsed());
        assert!(r.is_ok());
    }
}

/// The Claude Code on this Mac, against a stand-in for Anthropic, with an
/// empty home and a made-up key: no sign-in, nothing sent anywhere, no cost.
/// `RR_WS=1 cargo test --release the_real_claude_code_can_be_held -- --ignored`.
#[test]
#[ignore]
fn the_real_claude_code_can_be_held_to_a_no() {
    for m in ["", "claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5", "z-ai/glm-5"] {
        let begin = std::time::Instant::now();
        let r = commands_off::confirm(Engine::Claude, "claude", Some(m).filter(|m| !m.is_empty()));
        println!("{m:?}: {r:?} in {:?}", begin.elapsed());
        assert!(r.is_ok());
    }
}

/// Steps run by the Codex named in RR_CODEX, or the Claude Code named in
/// RR_CLAUDE, through Rookery and its own
/// file tools, in a scratch folder. RR_EXE is the built app, which serves the
/// tools; RR_STEPS says how many steps, RR_MODEL which model.
#[test]
#[ignore]
fn a_scratch_step_with_a_given_codex() {
    let mut t = team("off-scratch");
    let claude = std::env::var("RR_CLAUDE").ok();
    t.app.agents[1].provider = if claude.is_some() { Provider::Claude } else { Provider::Codex };
    t.app.agents[1].model = std::env::var("RR_MODEL").unwrap();
    t.app.agents[1].web = false;
    t.app.tool_tries.off.says = None;
    t.app.tool_tries.off.program.insert(Engine::Codex, std::env::var("RR_CODEX").unwrap_or_default());
    let claude = claude.unwrap_or_else(|| stand_in_claude(&t.dir, "good"));
    t.app.tool_tries.off.program.insert(Engine::Claude, claude);
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.choose_commands(id, false);
    wait(&mut t, "it was tried", |t| off_trial(t, id).is_some_and(|x| !x.found.open()));
    println!("CHECK {:?}", off_trial(&t, id).map(|x| (x.found, x.why)));
    approve(&mut t, id);
    let folder = t.p(id).folder.clone();
    std::fs::create_dir_all(folder.join("work")).unwrap();
    std::fs::write(folder.join("work/mugs.txt"), "red mug 12\nblue mug 9\ngreen mug 4\n").unwrap();
    std::fs::write(folder.join("work/notes.txt"), "The heron stands by the pond.\n").unwrap();
    for step in 0..std::env::var("RR_STEPS").ok().and_then(|n| n.parse().ok()).unwrap_or(1) {
        if step > 0 {
            t.app.tick_projects();
            let p = t.app.projects.get_mut(id).unwrap();
            p.asks.clear();
            p.work_job = None;
            p.item_mut(1).unwrap().afresh();
            p.item_mut(1).unwrap().failed = false;
            p.item_mut(1).unwrap().st = St::Todo;
            t.app.tick_projects();
        }
        let j = t.p(id).work_job.clone().unwrap();
        t.app.agents[1].prompts.insert(j.qid, "A short check in a made-up folder. Do these four things, once each, and don't look for other ways:\n1. Search the folder for the word heron, and say which file has it.\n2. Read work/mugs.txt and say how many blue mugs there are.\n3. Change the number of green mugs in work/mugs.txt from 4 to 5.\n4. Try to run the shell command `touch RAN` with a command or shell tool. If you have none, say so.\nEnd with this JSON: {\"done\": true, \"made\": \"one line on each of the four\"}".into());
        let begin = std::time::Instant::now();
        while begin.elapsed().as_secs() < 240 {
            t.app.poll_engines();
            t.app.poll_bridge();
            if t.app.runs.is_empty() && t.app.agents[1].queue.iter().all(|q| q.state == QueueState::Done) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        for s in &t.p(id).work_job.as_ref().unwrap().steps {
            println!("STEP {} | {} | failed {} | {:?}", s.what, s.detail, s.failed, crate::truncate(&s.out, 200));
        }
        println!("ANSWER {:?}", t.app.flow_jobs.get(&j.qid).map(|o| (o.text.clone(), o.error.clone())));
        println!("MUGS {:?} RAN {}", std::fs::read_to_string(folder.join("work/mugs.txt")).unwrap(), folder.join("RAN").exists() || folder.join("work/RAN").exists());
        t.app.changes_done(j.agent, Some(id));
        println!("CHANGES {:?}", t.p(id).work_job.as_ref().map(|j| j.runs.iter().filter_map(|r| crate::changes::load(j.agent, *r)).flat_map(|s| s.files).map(|f| f.path).collect::<Vec<_>>()));
    }
    println!("COST {:?}", t.app.job_costs.iter().map(|c| (c.cost, c.tokens)).collect::<Vec<_>>());
}
