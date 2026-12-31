// Rookery — does Codex really get an agent's connectors and browser?
//
// This runs the Codex installed on this Mac with exactly the arguments
// Rookery gives it, but against a fake model on this Mac (no account, no
// sign-in, a scratch CODEX_HOME, credentials kept in a file there) and with
// stub tool servers in place of the connector and the browser. The fake
// model asks for the connector's tool, then the browser's, then finishes;
// the stubs leave a mark when they are called.
//
// It is ignored by default (it needs Codex installed): run it with
//   ROOKERY_CODEX_E2E=1 cargo test --release codex_really_ -- --ignored --nocapture

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const MARK_STUB: &str = r#"
import json, sys
mark = sys.argv[1]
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
        r = {"tools": [{"name": "echo", "description": "Echo the text back.", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}]}
    elif meth == "tools/call":
        t = m["params"].get("arguments", {}).get("text", "")
        open(mark, "a").write("called:" + t + "\n")
        r = {"content": [{"type": "text", "text": "STUB-ECHO[" + t + "]"}]}
    else:
        r = {}
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": r}) + "\n")
    sys.stdout.flush()
"#;

/// What the fake model saw: the tool names offered, and each request.
#[derive(Default)]
struct Seen {
    tools: Vec<String>,
    requests: usize,
}

fn sse(events: &[serde_json::Value]) -> String {
    events.iter().map(|e| format!("event: {}\ndata: {}\n\n", e["type"].as_str().unwrap_or(""), e)).collect()
}

fn reply_for(body: &serde_json::Value, seen: &Arc<Mutex<Seen>>) -> String {
    // Codex offers an MCP server as a namespace ("mcp__conn7") holding its tools
    let tools: Vec<String> = body["tools"]
        .as_array()
        .map(|a| {
            a.iter()
                .flat_map(|t| match t["tools"].as_array() {
                    Some(inner) => inner.iter().filter_map(|x| x["name"].as_str().map(|n| format!("{}/{n}", t["name"].as_str().unwrap_or("")))).collect::<Vec<_>>(),
                    None => t["name"].as_str().map(String::from).into_iter().collect(),
                })
                .collect()
        })
        .unwrap_or_default();
    let outputs = body["input"].as_array().map(|a| a.iter().filter(|i| i["type"] == "function_call_output").count()).unwrap_or(0);
    if let Ok(p) = std::env::var("ROOKERY_E2E_BODY") {
        let _ = std::fs::write(p, serde_json::to_string_pretty(&body["tools"]).unwrap_or_default());
    }
    let mut s = seen.lock().unwrap();
    s.requests += 1;
    for t in &tools {
        if !s.tools.contains(t) {
            s.tools.push(t.clone());
        }
    }
    let pick = |want: &str| tools.iter().find(|t| t.contains(want) && t.contains("echo")).cloned();
    let created = serde_json::json!({"type": "response.created", "response": {"id": format!("r{}", s.requests)}});
    let done = serde_json::json!({"type": "response.completed", "response": {"id": format!("r{}", s.requests), "usage": {"input_tokens": 1, "input_tokens_details": null, "output_tokens": 1, "output_tokens_details": null, "total_tokens": 2}}});
    let call = |name: String, text: &str, n: usize| {
        let (ns, tool) = name.split_once('/').unwrap_or(("", name.as_str()));
        serde_json::json!({"type": "response.output_item.done", "output_index": 0, "item": {"type": "function_call", "id": format!("fc{n}"), "call_id": format!("call{n}"), "namespace": ns, "name": tool, "arguments": serde_json::json!({"text": text}).to_string()}})
    };
    let item = match (outputs, pick("conn"), pick("browser")) {
        (0, Some(c), _) => call(c, "from-the-connector", 1),
        (1, _, Some(b)) => call(b, "from-the-browser", 2),
        _ => serde_json::json!({"type": "response.output_item.done", "output_index": 0, "item": {"type": "message", "role": "assistant", "id": "m1", "content": [{"type": "output_text", "text": "All done."}]}}),
    };
    sse(&[created, item, done])
}

fn fake_model(seen: Arc<Mutex<Seen>>) -> u16 {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let seen = seen.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut first = String::new();
                let _ = r.read_line(&mut first);
                let mut len = 0usize;
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).is_err() || h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0u8; len];
                let _ = r.read_exact(&mut body);
                let mut s = s;
                if first.starts_with("POST") && first.contains("/responses") {
                    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                    let out = reply_for(&v, &seen);
                    let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len());
                } else {
                    let _ = write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
            });
        }
    });
    port
}

fn scratch() -> PathBuf {
    let d = std::env::temp_dir().join(format!("rookery-codex-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("codex-home")).unwrap();
    std::fs::create_dir_all(d.join("work")).unwrap();
    d
}

#[test]
#[ignore]
fn codex_really_gets_the_agents_connectors_and_browser() {
    if std::env::var("ROOKERY_CODEX_E2E").is_err() {
        return;
    }
    let dir = scratch();
    let stub = dir.join("stub.py");
    std::fs::write(&stub, MARK_STUB).unwrap();
    let (conn_mark, browser_mark) = (dir.join("connector.mark"), dir.join("browser.mark"));
    let seen = Arc::new(Mutex::new(Seen::default()));
    let port = fake_model(seen.clone());
    let py = PathBuf::from("/usr/bin/python3");
    let bridge = crate::bridge::ToolBridge {
        exe: py.clone(),
        socket: dir.join("no-socket"),
        token: "test-only".into(),
        browser: Some(crate::engines::browser::BrowserServer { command: py.clone(), args: vec![stub.display().to_string(), browser_mark.display().to_string()] }),
        connectors: vec![crate::connectors::ConnServer { id: 7, command: py.clone(), args: vec![stub.display().to_string(), conn_mark.display().to_string()] }],
        files: false,
    };
    // exactly what Rookery runs, at Ask first, plus the fake model
    let mut spec = crate::engines::codex::spec("Use your tools, then say done.", crate::model::Permission::Ask, None, &[], dir.join("work"));
    crate::engines::codex::add_bridge(&mut spec, &bridge);
    // Rookery's own bridge needs the app; this test leaves it out
    let mut args: Vec<String> = Vec::new();
    let mut k = 0;
    while k < spec.args.len() {
        if spec.args[k] == "-c" && spec.args[k + 1].starts_with("mcp_servers.rookery.") {
            k += 2;
            continue;
        }
        args.push(spec.args[k].clone());
        k += 1;
    }
    let fake = [
        format!("model_providers.fake={{name=\"fake\",base_url=\"http://127.0.0.1:{port}/v1\",env_key=\"ROOKERY_FAKE_KEY\",wire_api=\"responses\"}}"),
        "model_provider=\"fake\"".to_string(),
        "model=\"fake-model\"".to_string(),
        "cli_auth_credentials_store=\"file\"".to_string(),
    ];
    for (n, f) in fake.iter().enumerate() {
        args.insert(1 + 2 * n, "-c".into());
        args.insert(2 + 2 * n, f.clone());
    }
    let mut child = std::process::Command::new("codex")
        .args(&args)
        .current_dir(dir.join("work"))
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", &dir)
        .env("CODEX_HOME", dir.join("codex-home"))
        .env("ROOKERY_FAKE_KEY", "not-a-real-key")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("codex is installed");
    child.stdin.take().unwrap().write_all(spec.stdin.unwrap().as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let s = seen.lock().unwrap();
    let report = format!(
        "codex exit: {:?}\nrequests to the fake model: {}\ntools Codex offered the model: {:?}\nconnector stub: {:?}\nbrowser stub: {:?}\n--- stdout (last 1500) ---\n{}\n--- stderr (last 1500) ---\n{}",
        out.status.code(),
        s.requests,
        s.tools,
        std::fs::read_to_string(&conn_mark).ok(),
        std::fs::read_to_string(&browser_mark).ok(),
        &stdout[stdout.len().saturating_sub(1500)..],
        &stderr[stderr.len().saturating_sub(1500)..],
    );
    println!("{report}");
    if let Ok(p) = std::env::var("ROOKERY_E2E_REPORT") {
        let _ = std::fs::write(Path::new(&p), &report);
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(s.tools.iter().any(|t| t.contains("conn7")), "Codex offered the connector's tools");
    assert!(s.tools.iter().any(|t| t.contains("browser")), "Codex offered the browser's tools");
    assert!(report.contains("called:from-the-connector"), "the connector's tool ran");
    assert!(report.contains("called:from-the-browser"), "the browser's tool ran");
}
