//! The real engine files, plus stand-ins for what they take from
//! `app/src/engines/mod.rs`. The parsers use most of these; the proofs only
//! need `RunSpec`.
use std::path::PathBuf;
use std::time::Duration;

#[path = "../../../../../../app/src/engines/claude.rs"]
pub mod claude;
#[path = "../../../../../../app/src/engines/codex.rs"]
pub mod codex;

pub enum EngineEvent {
    Session(String),
    Text(String),
    Tool { name: String, detail: String },
    ToolResult { failed: bool, text: String },
    Did { id: String, what: String, detail: String },
    Got { id: String, failed: bool, text: String },
    LimitResets(i64),
    Denied(String),
    NeedsApproval { action: String, detail: String, grant: String },
    Usage(u32),
    Spend(Spend),
    Done,
    Error(String),
}

pub trait LineParser: Send {
    fn parse(&mut self, line: &str) -> Vec<EngineEvent>;
    fn finish(&mut self, code: Option<i32>) -> Vec<EngineEvent>;
}

pub struct RunSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub stdin: Option<String>,
    pub timeout: Duration,
    pub display: String,
    pub install_hint: String,
    pub env: Vec<(String, String)>,
}

#[derive(Default)]
pub struct Spend {
    pub model: String,
    pub input: u64,
    pub cached: u64,
    pub cache_write: u64,
    pub output: u64,
    pub cost_usd: Option<f64>,
}

pub const USED_SKILL: &str = "Used skill";
pub fn skill_read_by(_command: &str) -> Option<String> {
    None
}
pub const PROOF_OUT: usize = 12_000;
pub fn both_ends(_t: &str, _n: usize) -> String {
    String::new()
}
pub fn call_detail(_input: &serde_json::Value) -> String {
    String::new()
}
pub fn tool_detail(_input: &serde_json::Value) -> String {
    String::new()
}
pub fn explain(_display: &str, _why: &str) -> String {
    String::new()
}
