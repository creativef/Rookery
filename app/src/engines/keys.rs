// Rookery — providers you connect with an API key (OpenRouter, DeepSeek).
//
// The key is kept in the macOS Keychain, never in Rookery's save file, its
// logs or the diagnostics file. Agents on these providers run through Claude
// Code, pointed at the provider's Anthropic-compatible address.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum KeyProvider {
    OpenRouter,
    DeepSeek,
}

impl KeyProvider {
    pub const ALL: [KeyProvider; 2] = [KeyProvider::OpenRouter, KeyProvider::DeepSeek];

    pub fn display(self) -> &'static str {
        match self {
            KeyProvider::OpenRouter => "OpenRouter",
            KeyProvider::DeepSeek => "DeepSeek",
        }
    }
    /// Where the person gets a key.
    pub fn key_page(self) -> &'static str {
        match self {
            KeyProvider::OpenRouter => "https://openrouter.ai/settings/keys",
            KeyProvider::DeepSeek => "https://platform.deepseek.com/api_keys",
        }
    }
    /// The provider's Anthropic-compatible address, for ANTHROPIC_BASE_URL.
    pub fn base_url(self) -> &'static str {
        match self {
            // Not /api/v1: Claude Code adds /v1 itself.
            KeyProvider::OpenRouter => "https://openrouter.ai/api",
            KeyProvider::DeepSeek => "https://api.deepseek.com/anthropic",
        }
    }
    pub fn default_model(self) -> &'static str {
        match self {
            KeyProvider::OpenRouter => "~anthropic/claude-sonnet-latest",
            KeyProvider::DeepSeek => "deepseek-v4-pro",
        }
    }
    pub fn model_hint(self) -> &'static str {
        match self {
            KeyProvider::OpenRouter => "An OpenRouter model id, like anthropic/claude-sonnet-5. Anthropic models work best.",
            KeyProvider::DeepSeek => "deepseek-v4-pro or deepseek-flash.",
        }
    }
    fn service(self) -> &'static str {
        match self {
            KeyProvider::OpenRouter => "Rookery: OpenRouter API key",
            KeyProvider::DeepSeek => "Rookery: DeepSeek API key",
        }
    }
}

const ACCOUNT: &str = "rookery";

/// A quick sanity check before saving, so a stray paste isn't stored.
pub fn looks_like_key(key: &str) -> Result<(), String> {
    let k = key.trim();
    if k.len() < 16 {
        return Err("That's too short to be an API key.".into());
    }
    if k.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("An API key has no spaces or line breaks.".into());
    }
    Ok(())
}

#[cfg(all(target_os = "macos", not(test)))]
mod store {
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};

    pub fn set(service: &str, account: &str, key: &str) -> Result<(), String> {
        if !crate::moving::real_data_allowed() {
            return Err(crate::moving::REFUSED.into());
        }
        set_generic_password(service, account, key.as_bytes()).map_err(|e| e.to_string())
    }
    pub fn get(service: &str, account: &str) -> Option<String> {
        if !crate::moving::real_data_allowed() {
            return None;
        }
        get_generic_password(service, account)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
    }
    /// Ok(None) only when there is no such key; Err when macOS refused or failed.
    pub fn get_checked(service: &str, account: &str) -> Result<Option<String>, String> {
        if !crate::moving::real_data_allowed() {
            return Err(crate::moving::REFUSED.into());
        }
        match get_generic_password(service, account) {
            Ok(b) => Ok(String::from_utf8(b).ok()),
            Err(e) if e.code() == -25300 => Ok(None), // errSecItemNotFound
            Err(e) => Err(e.to_string()),
        }
    }
    pub fn delete(service: &str, account: &str) {
        if !crate::moving::real_data_allowed() {
            return;
        }
        let _ = delete_generic_password(service, account);
    }
}

// In tests, and elsewhere than macOS, keys live in memory only: tests must
// never read, write or delete the real Keychain.
#[cfg(any(not(target_os = "macos"), test))]
mod store {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static MEM: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

    pub fn set(service: &str, account: &str, key: &str) -> Result<(), String> {
        let mut m = MEM.lock().unwrap();
        m.get_or_insert_with(HashMap::new).insert(format!("{service}/{account}"), key.to_string());
        Ok(())
    }
    pub fn get(service: &str, account: &str) -> Option<String> {
        MEM.lock().unwrap().as_ref()?.get(&format!("{service}/{account}")).cloned()
    }
    pub fn get_checked(service: &str, account: &str) -> Result<Option<String>, String> {
        Ok(get(service, account))
    }
    pub fn delete(service: &str, account: &str) {
        if let Some(m) = MEM.lock().unwrap().as_mut() {
            m.remove(&format!("{service}/{account}"));
        }
    }
}

/// The store itself, for values that aren't API keys (connector secrets).
pub fn store_set(service: &str, account: &str, value: &str) -> Result<(), String> {
    store::set(service, account, value)
}

pub fn store_get(service: &str, account: &str) -> Option<String> {
    store::get(service, account)
}

pub fn store_delete(service: &str, account: &str) {
    store::delete(service, account)
}

pub fn save(kind: KeyProvider, key: &str) -> Result<(), String> {
    looks_like_key(key)?;
    store::set(kind.service(), ACCOUNT, key.trim())
}

pub fn load(kind: KeyProvider) -> Option<String> {
    store::get(kind.service(), ACCOUNT).filter(|k| !k.is_empty())
}

/// The key, telling "there is none" (Ok(None)) from "macOS wouldn't give it" (Err).
pub fn load_checked(kind: KeyProvider) -> Result<Option<String>, String> {
    store::get_checked(kind.service(), ACCOUNT).map(|k| k.filter(|k| !k.is_empty()))
}

pub fn remove(kind: KeyProvider) {
    store::delete(kind.service(), ACCOUNT);
}

/// The Keychain entry for a provider the person added themselves.
fn custom_service(id: u64) -> String {
    format!("Rookery: provider {id} key")
}

pub fn save_custom(id: u64, key: &str) -> Result<(), String> {
    looks_like_key(key)?;
    store::set(&custom_service(id), ACCOUNT, key.trim())
}

pub fn load_custom(id: u64) -> Option<String> {
    store::get(&custom_service(id), ACCOUNT).filter(|k| !k.is_empty())
}

pub fn remove_custom(id: u64) {
    store::delete(&custom_service(id), ACCOUNT);
}

/// A login saved for one agent's browser.
fn login_service(agent_id: u64) -> String {
    format!("Rookery: agent {agent_id} browser login")
}

pub fn save_login(agent_id: u64, name: &str, value: &str) -> Result<(), String> {
    store::set(&login_service(agent_id), name, value)
}

pub fn load_login(agent_id: u64, name: &str) -> Option<String> {
    store::get(&login_service(agent_id), name).filter(|v| !v.is_empty())
}

pub fn remove_login(agent_id: u64, name: &str) {
    store::delete(&login_service(agent_id), name);
}

/// Environment for a Claude Code run that goes to this provider instead of
/// Anthropic. ANTHROPIC_API_KEY is blanked so a key in the person's own
/// environment can't win over this one.
pub fn gateway_env(kind: KeyProvider, key: &str, model: &str) -> Vec<(String, String)> {
    let model = if model.trim().is_empty() { kind.default_model() } else { model.trim() };
    anthropic_env(kind.base_url(), key, model)
}

/// Point Claude Code at any Anthropic-compatible address, with one model for
/// every role (main, background and sub-agents).
pub fn anthropic_env(base_url: &str, token: &str, model: &str) -> Vec<(String, String)> {
    let mut v = vec![
        ("ANTHROPIC_BASE_URL".to_string(), base_url.trim_end_matches('/').to_string()),
        ("ANTHROPIC_AUTH_TOKEN".to_string(), token.to_string()),
        ("ANTHROPIC_API_KEY".to_string(), String::new()),
        // local servers (LM Studio) choke on Claude Code's attribution header
        ("CLAUDE_CODE_ATTRIBUTION_HEADER".to_string(), "0".to_string()),
        ("ANTHROPIC_MODEL".to_string(), model.to_string()),
    ];
    for role in ["ANTHROPIC_DEFAULT_OPUS_MODEL", "ANTHROPIC_DEFAULT_SONNET_MODEL", "ANTHROPIC_DEFAULT_HAIKU_MODEL", "ANTHROPIC_DEFAULT_FABLE_MODEL", "CLAUDE_CODE_SUBAGENT_MODEL"] {
        v.push((role.to_string(), model.to_string()));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_are_checked_before_saving() {
        assert!(save(KeyProvider::DeepSeek, "short").is_err());
        assert!(save(KeyProvider::DeepSeek, "sk-abc def ghi jkl mno").is_err());
        save(KeyProvider::DeepSeek, "  sk-0123456789abcdef  ").unwrap();
        assert_eq!(load(KeyProvider::DeepSeek).as_deref(), Some("sk-0123456789abcdef"));
        remove(KeyProvider::DeepSeek);
        assert!(load(KeyProvider::DeepSeek).is_none());
    }

    #[test]
    fn gateway_points_claude_code_at_the_provider() {
        let env = gateway_env(KeyProvider::OpenRouter, "sk-or-x", "");
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("ANTHROPIC_BASE_URL"), Some("https://openrouter.ai/api"));
        assert_eq!(get("ANTHROPIC_AUTH_TOKEN"), Some("sk-or-x"));
        assert_eq!(get("ANTHROPIC_API_KEY"), Some(""));
        assert_eq!(get("ANTHROPIC_MODEL"), Some("~anthropic/claude-sonnet-latest"));
        let d = gateway_env(KeyProvider::DeepSeek, "k", " deepseek-flash ");
        assert!(d.iter().any(|(n, v)| n == "ANTHROPIC_BASE_URL" && v == "https://api.deepseek.com/anthropic"));
        assert!(d.iter().any(|(n, v)| n == "ANTHROPIC_MODEL" && v == "deepseek-flash"));
    }
}
