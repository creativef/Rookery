// Rookery — which models each provider offers, and the providers the person
// adds themselves (a hosted service, or a model server on this Mac).
//
// Everything added here runs through Claude Code pointed at the provider's
// Anthropic-compatible address, the same way OpenRouter and DeepSeek do.
// Ollama, LM Studio and llama.cpp all speak that API locally, and so do many
// hosted services (Kimi, for one).
//
// Model lists come from the provider itself (`/v1/models`), fetched with the
// Mac's own `curl` on a background thread. The key goes to curl on stdin,
// never on its command line, so other programs can't read it.

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};

use serde::{Deserialize, Serialize};

use crate::engines::keys::KeyProvider;
use crate::model::App;
use crate::providers::Provider;

/// A provider the person added.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct CustomProvider {
    pub id: u64,
    pub name: String,
    /// The Anthropic-compatible address, without /v1 (Claude Code adds it).
    pub base_url: String,
    /// A model server on this Mac: no key needed.
    pub local: bool,
}

impl CustomProvider {
    /// The token a run sends: the saved key, or a stand-in word that local
    /// servers accept.
    pub fn token(&self) -> Option<String> {
        crate::engines::keys::load_custom(self.id).or_else(|| self.local.then(|| local_token(&self.base_url)))
    }
}

fn local_token(base: &str) -> String {
    if base.contains(":1234") { "lmstudio".into() } else if base.contains(":11434") { "ollama".into() } else { "local".into() }
}

/// The add-a-provider form's fields (the key field empties once saved).
#[derive(Default)]
pub struct Form {
    pub open: bool,
    pub preset: usize,
    pub name: String,
    pub base_url: String,
    pub key: String,
    pub error: String,
}

/// Ready-made addresses for the add form.
pub struct Preset {
    pub name: &'static str,
    pub base_url: &'static str,
    pub local: bool,
    pub note: &'static str,
}

pub const PRESETS: [Preset; 4] = [
    Preset { name: "Ollama", base_url: "http://localhost:11434", local: true, note: "Models you pulled with Ollama, on this Mac. Needs Ollama 0.14 or newer." },
    Preset { name: "LM Studio", base_url: "http://localhost:1234", local: true, note: "Turn on the local server in LM Studio (Developer tab). Needs LM Studio 0.4.1 or newer." },
    Preset { name: "Kimi", base_url: "https://api.moonshot.ai/anthropic", local: false, note: "Moonshot's Kimi models with a key from platform.moonshot.ai." },
    Preset { name: "Other", base_url: "", local: false, note: "Any service with an Anthropic-compatible API: paste its address and key." },
];

/// One model in a picker: the id the engine gets, and what the person reads.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelChoice {
    pub id: String,
    pub label: String,
    /// US dollars per token, when the provider publishes it (OpenRouter).
    pub price: Option<Price>,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    /// Reading from the prompt cache; the input price when not listed.
    pub cache_read: f64,
    /// Writing to the prompt cache; the input price when not listed.
    pub cache_write: f64,
}

impl Price {
    pub fn cost(&self, s: &crate::engines::Spend) -> f64 {
        s.input as f64 * self.input + s.output as f64 * self.output + s.cached as f64 * self.cache_read + s.cache_write as f64 * self.cache_write
    }
}

/// OpenRouter's `pricing` block: dollars per token, as strings.
fn price_of(m: &serde_json::Value) -> Option<Price> {
    let p = m.get("pricing")?;
    let f = |k: &str| p.get(k).and_then(|v| v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64())).filter(|x| *x >= 0.0);
    let input = f("prompt")?;
    let output = f("completion")?;
    Some(Price { input, output, cache_read: f("input_cache_read").unwrap_or(input), cache_write: f("input_cache_write").unwrap_or(input) })
}

impl ModelChoice {
    fn new(id: &str, label: &str) -> ModelChoice {
        ModelChoice { id: id.into(), label: label.into(), price: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Listing {
    Loading,
    Ready(Vec<ModelChoice>),
    Failed(String),
}

/// Model lists by source, filled in the background.
pub struct Catalog {
    /// Pictures of the app: never fetch.
    pub offline: bool,
    lists: HashMap<String, Listing>,
    tx: Sender<(String, Listing)>,
    rx: Receiver<(String, Listing)>,
}

impl Catalog {
    #[cfg(test)]
    pub fn set_listing_for_test(&mut self, key: String, models: Vec<ModelChoice>) {
        self.lists.insert(key, Listing::Ready(models));
    }
}

impl Default for Catalog {
    fn default() -> Self {
        let (tx, rx) = channel();
        Catalog { offline: false, lists: HashMap::new(), tx, rx }
    }
}

/// Where a provider's models come from.
pub fn source(p: Provider, endpoint: u64) -> String {
    match p {
        Provider::Custom => format!("custom:{endpoint}"),
        _ => format!("{}", p.label().to_lowercase()),
    }
}

/// Claude Code's models. An empty id means "leave it to Claude Code".
pub fn claude_models() -> Vec<ModelChoice> {
    vec![
        ModelChoice::new("", "Claude Code default"),
        ModelChoice::new("claude-opus-5-5", "Opus 5.5"),
        ModelChoice::new("claude-sonnet-5-5", "Sonnet 5.5"),
        ModelChoice::new("claude-haiku-5-5", "Haiku 5.5"),
        ModelChoice::new("claude-fable-5-2", "Fable 5.2"),
    ]
}

/// Codex's models: the list Codex itself keeps after you sign in
/// (~/.codex/models_cache.json), else the ones it ships with.
pub fn codex_models() -> Vec<ModelChoice> {
    let mut v = vec![ModelChoice::new("", "Codex default")];
    let home = std::env::var("HOME").unwrap_or_default();
    let cached = std::fs::read_to_string(std::path::Path::new(&home).join(".codex").join("models_cache.json"))
        .ok()
        .map(|t| codex_cache_models(&t))
        .unwrap_or_default();
    if cached.is_empty() {
        for (id, label) in [("gpt-6.3-astra", "GPT-6.3-Astra"), ("gpt-6.2-sol", "GPT-6.2-Sol"), ("gpt-6.1-terra", "GPT-6.1 Terra"), ("gpt-6-luna", "GPT-6-Luna"), ("gpt-5.5", "GPT-5.5")] {
            v.push(ModelChoice::new(id, label));
        }
    } else {
        v.extend(cached);
    }
    v
}

/// The models Codex shows in its own picker, from its cache file.
pub fn codex_cache_models(text: &str) -> Vec<ModelChoice> {
    let Ok(j) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
    j["models"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|m| m["visibility"].as_str().map_or(true, |v| v == "list"))
                .filter_map(|m| {
                    let id = m["slug"].as_str()?;
                    Some(ModelChoice::new(id, m["display_name"].as_str().unwrap_or(id)))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Read an OpenAI- or Anthropic-style `/v1/models` answer: `data[].id`, with
/// `display_name` or `name` when there is one. Ollama answers `models[].name`
/// on its own API, so that shape is read too.
/// Only models an agent can talk to. OpenRouter also lists batch-only
/// variants (`...:batch`, refused by its chat endpoint) and models that make
/// pictures or sound instead of text.
fn chat_model(m: &serde_json::Value) -> bool {
    let id = m["id"].as_str().unwrap_or_default();
    if id.ends_with(":batch") {
        return false;
    }
    match m["architecture"]["output_modalities"].as_array() {
        Some(out) => out.iter().any(|o| o.as_str() == Some("text")),
        None => true,
    }
}

pub fn parse_models(text: &str) -> Result<Vec<ModelChoice>, String> {
    let j: serde_json::Value = serde_json::from_str(text).map_err(|_| "The answer wasn't a list of models.".to_string())?;
    if let Some(msg) = j["error"]["message"].as_str().or_else(|| j["error"].as_str()) {
        return Err(msg.to_string());
    }
    let arr = j["data"].as_array().or_else(|| j["models"].as_array()).ok_or("The answer wasn't a list of models.")?;
    let mut v: Vec<ModelChoice> = arr
        .iter()
        .filter(|m| chat_model(m))
        .filter_map(|m| {
            let id = m["id"].as_str().or_else(|| m["name"].as_str())?;
            let label = m["display_name"].as_str().or_else(|| m["name"].as_str()).unwrap_or(id);
            Some(ModelChoice { price: price_of(m), ..ModelChoice::new(id, label) })
        })
        .collect();
    v.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
    v.dedup_by(|a, b| a.id == b.id);
    Ok(v)
}

/// The cursor for the next page of an Anthropic-style list, if there is one.
pub fn next_page(text: &str) -> Option<String> {
    let j: serde_json::Value = serde_json::from_str(text).ok()?;
    if j["has_more"].as_bool() != Some(true) {
        return None;
    }
    j["last_id"].as_str().map(str::to_string)
}

/// GET one page with curl. The headers (and so the key) go in on stdin.
fn get(url: &str, token: Option<&str>, anthropic: bool) -> Result<String, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut headers = String::new();
    if anthropic {
        headers.push_str("anthropic-version: 2023-06-01\n");
    }
    if let Some(t) = token {
        headers.push_str(&format!("Authorization: Bearer {t}\n"));
        if anthropic {
            headers.push_str(&format!("x-api-key: {t}\n"));
        }
    }
    let child = Command::new("curl")
        .args(["-sS", "--max-time", "15", "-H", "@-", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else { return Err("curl isn't available on this Mac.".into()) };
    if let Some(mut s) = child.stdin.take() {
        let _ = s.write_all(headers.as_bytes());
    }
    let Ok(out) = child.wait_with_output() else { return Err("The request didn't finish.".into()) };
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(if err.contains("onnect") || err.contains("refused") {
            "Nothing answered at that address. Is the server running?".into()
        } else if err.contains("resolve") {
            "That address can't be found.".into()
        } else {
            format!("Couldn't reach it: {}", err.trim().trim_start_matches("curl: "))
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The whole models list. Anthropic-style lists come in pages (20 by
/// default), so ask for big pages and follow `has_more` to the end.
fn fetch(url: &str, token: Option<&str>, anthropic: bool) -> Listing {
    let mut all: Vec<ModelChoice> = Vec::new();
    let sep = if url.contains('?') { '&' } else { '?' };
    let mut page_url = if anthropic { format!("{url}{sep}limit=1000") } else { url.to_string() };
    for _ in 0..30 {
        let text = match get(&page_url, token, anthropic) {
            Ok(t) => t,
            Err(e) if all.is_empty() => return Listing::Failed(e),
            Err(_) => break,
        };
        match parse_models(&text) {
            Ok(v) => all.extend(v),
            Err(e) if all.is_empty() => return Listing::Failed(e),
            Err(_) => break,
        }
        match next_page(&text) {
            Some(after) if anthropic => page_url = format!("{url}{sep}limit=1000&after_id={after}"),
            _ => break,
        }
    }
    all.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
    all.dedup_by(|a, b| a.id == b.id);
    if all.is_empty() {
        Listing::Failed("It answered, but lists no models yet.".into())
    } else {
        Listing::Ready(all)
    }
}

impl App {
    /// The models for a provider, starting a fetch the first time it's asked.
    pub fn models_for(&mut self, p: Provider, endpoint: u64) -> Listing {
        match p {
            Provider::Claude => return Listing::Ready(claude_models()),
            Provider::Codex => return Listing::Ready(codex_models()),
            _ => {}
        }
        let key = source(p, endpoint);
        if let Some(l) = self.catalog.lists.get(&key) {
            return l.clone();
        }
        self.refresh_models(p, endpoint);
        self.catalog.lists.get(&key).cloned().unwrap_or(Listing::Loading)
    }

    /// Fetch (again) in the background.
    pub fn refresh_models(&mut self, p: Provider, endpoint: u64) {
        let key = source(p, endpoint);
        let job: Option<(String, Option<String>)> = match p {
            Provider::OpenRouter => Some(("https://openrouter.ai/api/v1/models".into(), None)),
            Provider::DeepSeek => match crate::engines::keys::load(KeyProvider::DeepSeek) {
                Some(k) => Some(("https://api.deepseek.com/models".into(), Some(k))),
                None => {
                    self.catalog.lists.insert(key, Listing::Failed("Add your DeepSeek key first.".into()));
                    return;
                }
            },
            Provider::Custom => match self.custom_providers.iter().find(|c| c.id == endpoint) {
                Some(c) => Some((format!("{}/v1/models", c.base_url.trim_end_matches('/')), c.token())),
                None => {
                    self.catalog.lists.insert(key, Listing::Failed("That provider was removed.".into()));
                    return;
                }
            },
            _ => None,
        };
        let Some((url, token)) = job else { return };
        // OpenRouter and DeepSeek list models OpenAI-style (all at once); the
        // person's own providers speak Anthropic's API, which pages.
        let anthropic = p == Provider::Custom;
        self.catalog.lists.insert(key.clone(), Listing::Loading);
        if cfg!(test) || self.catalog.offline {
            // tests and pictures never touch the network
            return;
        }
        let tx = self.catalog.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send((key, fetch(&url, token.as_deref(), anthropic)));
        });
    }

    /// Look for Ollama and LM Studio on this Mac (once per start, or again on
    /// request). Results land under "probe:<name>".
    pub fn probe_local(&mut self, again: bool) {
        for p in PRESETS.iter().filter(|p| p.local) {
            let key = format!("probe:{}", p.name);
            if !again && self.catalog.lists.contains_key(&key) {
                continue;
            }
            self.catalog.lists.insert(key.clone(), Listing::Loading);
            if cfg!(test) || self.catalog.offline {
                continue;
            }
            let tx = self.catalog.tx.clone();
            let url = format!("{}/v1/models", p.base_url);
            std::thread::spawn(move || {
                let _ = tx.send((key, fetch(&url, None, false)));
            });
        }
    }

    /// Pictures of the app: two providers with model lists, and a found server.
    pub fn demo_providers(&mut self) {
        self.catalog.offline = true;
        let local = self.add_custom_provider("Ollama", "http://localhost:11434", true, "").unwrap_or(0);
        let kimi = self.add_custom_provider("Kimi", "https://api.moonshot.ai/anthropic", false, "sk-demo-0000000000000000").unwrap_or(0);
        let l = |ids: &[&str]| Listing::Ready(ids.iter().map(|i| ModelChoice::new(i, i)).collect());
        self.catalog.lists.insert(source(Provider::Custom, local), l(&["gpt-oss:20b", "llama3.3:70b", "qwen3.5", "qwen3.5-coder:32b"]));
        self.catalog.lists.insert(source(Provider::Custom, kimi), Listing::Ready(vec![ModelChoice::new("kimi-k3", "Kimi K3"), ModelChoice::new("kimi-k3-turbo", "Kimi K3 Turbo")]));
        self.catalog.lists.insert("probe:LM Studio".into(), l(&["mistral-small-3.2", "gemma-4-12b"]));
        self.catalog.lists.insert("probe:Ollama".into(), l(&["gpt-oss:20b"]));
        self.catalog.lists.insert(source(Provider::OpenRouter, 0), l(&["anthropic/claude-sonnet-5", "moonshotai/kimi-k3", "z-ai/glm-5"]));
    }

    pub fn probe(&self, name: &str) -> Option<&Listing> {
        self.catalog.lists.get(&format!("probe:{name}"))
    }

    /// Take finished fetches. Called every frame.
    pub fn poll_catalog(&mut self) {
        let mut got = false;
        while let Ok((k, l)) = self.catalog.rx.try_recv() {
            got |= matches!(l, Listing::Ready(_));
            self.catalog.lists.insert(k, l);
        }
        if got {
            self.reprice_spend();
        }
    }

    /// Add a provider. A key, when given, goes straight to the Keychain.
    pub fn add_custom_provider(&mut self, name: &str, base_url: &str, local: bool, key: &str) -> Result<u64, String> {
        let name = name.trim();
        let url = base_url.trim().trim_end_matches('/').trim_end_matches("/v1").to_string();
        if name.is_empty() {
            return Err("Give it a name.".into());
        }
        if !(url.starts_with("https://") || url.starts_with("http://localhost") || url.starts_with("http://127.0.0.1")) {
            return Err("The address must start with https:// (or http://localhost for this Mac).".into());
        }
        if !local && key.trim().is_empty() {
            return Err("A hosted provider needs its API key.".into());
        }
        self.seed_counter += 1;
        let id = self.seed_counter;
        if !key.trim().is_empty() {
            crate::engines::keys::save_custom(id, key)?;
        }
        self.custom_providers.push(CustomProvider { id, name: name.to_string(), base_url: url, local });
        self.refresh_models(Provider::Custom, id);
        Ok(id)
    }

    pub fn remove_custom_provider(&mut self, id: u64) {
        crate::engines::keys::remove_custom(id);
        self.custom_providers.retain(|c| c.id != id);
        self.catalog.lists.remove(&source(Provider::Custom, id));
    }

    pub fn custom(&self, id: u64) -> Option<&CustomProvider> {
        self.custom_providers.iter().find(|c| c.id == id)
    }

    /// A model's published price, if its list is loaded and gives one.
    pub fn price_for(&self, p: Provider, endpoint: u64, model: &str) -> Option<Price> {
        let model = model.trim().trim_end_matches(":batch");
        match self.catalog.lists.get(&source(p, endpoint)) {
            Some(Listing::Ready(v)) => v.iter().find(|c| c.id == model).and_then(|c| c.price),
            _ => None,
        }
    }

    /// What to call an agent's provider: the name the person gave it, for
    /// their own providers.
    pub fn provider_name(&self, p: Provider, endpoint: u64) -> String {
        match p {
            Provider::Custom => self.custom(endpoint).map(|c| c.name.clone()).unwrap_or_else(|| "Removed provider".into()),
            _ => p.label().to_string(),
        }
    }

    /// The name of a model as a person reads it.
    pub fn model_label(&self, p: Provider, model: &str) -> String {
        let m = model.trim();
        let defaults = matches!(p, Provider::Claude | Provider::Codex) && (m.is_empty() || m == crate::providers::model_name(p));
        if defaults {
            return crate::providers::model_name(p);
        }
        let list = match p {
            Provider::Claude => claude_models(),
            _ => Vec::new(),
        };
        list.into_iter().find(|c| c.id == m).map(|c| c.label).unwrap_or_else(|| m.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_lists_are_read_from_every_shape() {
        let openai = r#"{"object":"list","data":[{"id":"qwen3.5","object":"model"},{"id":"gpt-oss:20b"}]}"#;
        assert_eq!(parse_models(openai).unwrap().iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["gpt-oss:20b", "qwen3.5"]);
        let anthropic = r#"{"data":[{"id":"kimi-k3","display_name":"Kimi K3","type":"model"}]}"#;
        assert_eq!(parse_models(anthropic).unwrap()[0], ModelChoice::new("kimi-k3", "Kimi K3"));
        let ollama = r#"{"models":[{"name":"llama3.3:70b"}]}"#;
        assert_eq!(parse_models(ollama).unwrap()[0].id, "llama3.3:70b");
        assert_eq!(parse_models(r#"{"error":{"message":"Invalid key"}}"#).unwrap_err(), "Invalid key");
        let codex = r#"{"fetched_at":"x","models":[{"slug":"gpt-6.3-astra","display_name":"GPT-6.3-Astra","visibility":"list"},{"slug":"hidden","visibility":"hide"}]}"#;
        let or = r#"{"data":[
            {"id":"deepseek/deepseek-v4.1-flash","name":"DeepSeek Flash","architecture":{"output_modalities":["text"]}},
            {"id":"deepseek/deepseek-v4.1-flash-1017:batch","name":"DeepSeek Flash (batch)","architecture":{"output_modalities":["text"]}},
            {"id":"google/image-maker","name":"Image maker","architecture":{"output_modalities":["image"]}}]}"#;
        let ids: Vec<String> = parse_models(or).unwrap().into_iter().map(|m| m.id).collect();
        assert_eq!(ids, vec!["deepseek/deepseek-v4.1-flash".to_string()], "batch and image-only models are left out");
        assert_eq!(next_page(r#"{"data":[],"has_more":true,"last_id":"m20"}"#).as_deref(), Some("m20"));
        assert_eq!(next_page(r#"{"data":[],"has_more":false,"last_id":"m20"}"#), None);
        assert_eq!(next_page(r#"{"data":[]}"#), None);
        assert_eq!(codex_cache_models(codex), vec![ModelChoice::new("gpt-6.3-astra", "GPT-6.3-Astra")]);
    }

    #[test]
    fn added_providers_check_their_address_and_keep_the_key_out_of_the_save() {
        let mut app = App::demo();
        assert!(app.add_custom_provider("Kimi", "http://api.moonshot.ai/anthropic", false, "sk-0123456789abcdefgh").is_err(), "http is only for this Mac");
        assert!(app.add_custom_provider("Kimi", "https://api.moonshot.ai/anthropic", false, "").is_err(), "hosted needs a key");
        let id = app.add_custom_provider("Kimi", "https://api.moonshot.ai/anthropic/", false, "sk-0123456789abcdefgh").unwrap();
        assert_eq!(app.custom(id).unwrap().base_url, "https://api.moonshot.ai/anthropic");
        assert_eq!(app.custom(id).unwrap().token().as_deref(), Some("sk-0123456789abcdefgh"));
        let json = crate::persist::snapshot_json(&app);
        assert!(json.contains("api.moonshot.ai") && !json.contains("sk-0123456789"));

        let local = app.add_custom_provider("Ollama", "http://localhost:11434/v1", true, "").unwrap();
        assert_eq!(app.custom(local).unwrap().base_url, "http://localhost:11434");
        assert_eq!(app.custom(local).unwrap().token().as_deref(), Some("ollama"));
        assert_eq!(app.provider_name(Provider::Custom, local), "Ollama");

        app.remove_custom_provider(id);
        assert!(crate::engines::keys::load_custom(id).is_none());
    }
}
