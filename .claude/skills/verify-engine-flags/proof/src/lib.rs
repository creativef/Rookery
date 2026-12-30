//! Kani proofs: no permission level ever hands an engine a bypass flag.
//!
//! `engines/claude.rs` and `engines/codex.rs` below are Rookery's real files,
//! pulled in by path. Only what they import is a stand-in (`model`, `bridge`
//! and the types in `engines`), because the originals bring in the whole UI.
//! A new Permission level in the real code stops this from compiling until
//! the stand-in below, and the proofs, know about it.
#![allow(dead_code)]

pub mod model {
    /// Stand-in for `app/src/model/types.rs` `Permission`.
    #[derive(Clone, Copy, PartialEq, Eq)]
    #[cfg_attr(kani, derive(kani::Arbitrary))]
    pub enum Permission {
        Workspace,
        Ask,
        Full,
    }
}

pub mod bridge {
    pub const SERVER_NAME: &str = "rookery";
    /// Stand-in for `app/src/bridge.rs` `ToolBridge`, with the same shapes:
    /// rules are `mcp__...`, the config is one JSON object, and Codex
    /// overrides are `mcp_servers...` settings.
    pub struct ToolBridge {
        pub browser: Option<()>,
    }
    impl ToolBridge {
        pub fn claude_rules(&self) -> Vec<String> {
            let mut r = vec![String::from("mcp__rookery")];
            if self.browser.is_some() {
                r.push(String::from("mcp__browser"));
            }
            r
        }
        pub fn claude_config(&self) -> String {
            String::from("{}")
        }
        pub fn codex_overrides(&self) -> Vec<String> {
            vec![String::from("mcp_servers.rookery.args=[]")]
        }
    }
    pub fn call_timeout(_tool: &str) -> std::time::Duration {
        std::time::Duration::from_secs(1)
    }
}

pub mod engines;

#[cfg(kani)]
mod proofs;
