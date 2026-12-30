// Rookery — talking to the outside through macOS's own curl.
//
// Everything secret (a token, a password, a private calendar address) goes
// to curl in a config read from its stdin (`curl -K -`), never in its
// arguments, so it never shows in `ps` or a log. Mail to send or append
// goes in a file that only this user can read, removed straight after.

use std::io::Write;
use std::process::{Command, Stdio};

/// One curl config, built line by line.
#[derive(Default, Clone)]
pub struct Config {
    lines: Vec<String>,
}

/// A curl config string: quoted, with backslash escapes.
pub fn quoted(v: &str) -> String {
    let mut s = String::with_capacity(v.len() + 2);
    s.push('"');
    for c in v.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '"' => s.push_str("\\\""),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

impl Config {
    pub fn new(url: &str) -> Config {
        let mut c = Config::default();
        c.set("url", url);
        c
    }
    pub fn set(&mut self, key: &str, value: &str) -> &mut Config {
        self.lines.push(format!("{key} = {}", quoted(value)));
        self
    }
    pub fn flag(&mut self, key: &str) -> &mut Config {
        self.lines.push(key.to_string());
        self
    }
    pub fn header(&mut self, h: &str) -> &mut Config {
        self.set("header", h)
    }
    pub fn text(&self) -> String {
        let mut t = self.lines.join("\n");
        t.push('\n');
        t
    }
}

/// What came back.
#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// Run curl with this config. `seconds` bounds the whole call.
pub fn run(cfg: &Config, seconds: u32) -> Result<Vec<u8>, String> {
    let mut child = Command::new("/usr/bin/curl")
        .args(["-sS", "--max-time", &seconds.to_string(), "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "curl isn't available on this Mac.".to_string())?;
    if let Some(mut s) = child.stdin.take() {
        let _ = s.write_all(cfg.text().as_bytes());
    }
    let out = child.wait_with_output().map_err(|_| "The request didn't finish.".to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        return Err(plain_error(&err));
    }
    Ok(out.stdout)
}

/// curl's own words, put plainly.
pub fn plain_error(err: &str) -> String {
    let e = err.to_lowercase();
    if e.contains("login denied") || e.contains("authentication") || e.contains("535") || e.contains("access denied") {
        "The address or password was turned down. For Gmail, use an app password, not your normal one.".into()
    } else if e.contains("could not resolve") || e.contains("resolve host") {
        "That address can't be found. Is this Mac online?".into()
    } else if e.contains("connect") || e.contains("refused") {
        "Nothing answered at that address.".into()
    } else if e.contains("timed out") || e.contains("timeout") {
        "It took too long to answer.".into()
    } else {
        let first = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("it didn't work");
        crate::guard::scrub(first.trim_start_matches("curl: ").trim()).0
    }
}

/// An HTTP request: headers and status come back too.
pub fn http(cfg: &mut Config, seconds: u32) -> Result<Reply, String> {
    cfg.flag("include");
    let raw = run(cfg, seconds)?;
    Ok(split_reply(&String::from_utf8_lossy(&raw)))
}

/// Split `curl -i` output: the last header block, then the body.
pub fn split_reply(raw: &str) -> Reply {
    let mut rest = raw;
    let mut reply = Reply::default();
    // 1xx answers and proxies come first: keep the last block
    loop {
        let Some(end) = rest.find("\r\n\r\n").map(|i| (i, 4)).or_else(|| rest.find("\n\n").map(|i| (i, 2))) else {
            reply.body = rest.to_string();
            return reply;
        };
        let head = &rest[..end.0];
        let mut lines = head.lines();
        let status_line = lines.next().unwrap_or("");
        if !status_line.starts_with("HTTP/") {
            reply.body = rest.to_string();
            return reply;
        }
        reply.status = status_line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        reply.headers = lines.filter_map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))).collect();
        rest = &rest[end.0 + end.1..];
        if !(100..200).contains(&reply.status) {
            reply.body = rest.to_string();
            return reply;
        }
    }
}

/// A file only this user can read, for a message curl uploads. Removed
/// when dropped.
pub struct PrivateFile(pub std::path::PathBuf);

impl PrivateFile {
    pub fn new(content: &[u8]) -> Result<PrivateFile, String> {
        use std::os::unix::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("rookery-mail-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700));
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let path = dir.join(format!("m{n}.eml"));
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|e| e.to_string())?;
        f.write_all(content).map_err(|e| e.to_string())?;
        Ok(PrivateFile(path))
    }
}

impl Drop for PrivateFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_values_are_quoted_so_nothing_breaks_out() {
        let mut c = Config::new("https://x.test/");
        c.header("Authorization: Bearer a\"b\\c\nurl = \"https://evil.test\"");
        let t = c.text();
        assert_eq!(t.lines().count(), 2, "{t}");
        assert!(t.contains("\\\"") && t.contains("\\n"));
    }

    #[test]
    fn a_reply_is_split_after_any_continue() {
        let r = split_reply("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nMcp-Session-Id: abc\r\n\r\n{\"ok\":1}");
        assert_eq!(r.status, 200);
        assert_eq!(r.header("mcp-session-id"), Some("abc"));
        assert_eq!(r.body, "{\"ok\":1}");
    }

    #[test]
    fn secrets_never_go_on_curls_command_line() {
        let src = include_str!("curlio.rs");
        let run = &src[src.find("pub fn run(").unwrap()..];
        let run = &run[..run.find("\n}\n").unwrap()];
        assert!(run.contains("\"-K\", \"-\""));
        assert!(!run.contains("cfg.text()") || run.contains("write_all(cfg.text()"), "the config goes on stdin");
    }
}
