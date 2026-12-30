// Rookery — the engines an agent can run on.
//
// The scripted stand-ins have
// their own short, neutral names and marks so the app doesn't wear another
// company's trade dress. Each one can be swapped for a real service later.

use crate::icons::Icon;
use crate::theme::*;
use egui::Color32;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Provider {
    /// Claude Code, run headless on this Mac with its own sign-in. Real.
    Claude,
    /// OpenAI's Codex CLI, run headless on this Mac with its own sign-in. Real.
    Codex,
    /// Many hosted models through one OpenRouter API key, run by Claude Code. Real.
    OpenRouter,
    /// DeepSeek's models with a DeepSeek API key, run by Claude Code. Real.
    DeepSeek,
    Sol,      // big hosted chat model
    Lumen,    // hosted model, long documents
    Verse,    // hosted model, code-heavy
    Halo,     // hosted model, careful reasoning
    Kite,     // hosted model, fast and cheap
    Lantern,  // hosted model, search-ish
    Ember,    // hosted model, small and local-friendly
    Local,    // a model server on this machine (Ollama / LM Studio style)
    Custom,   // any OpenAI-compatible endpoint
}

pub struct ProviderInfo {
    pub label: &'static str,
    pub blurb: &'static str,
    pub icon: Icon,
    pub tint: Color32,
    /// Rough size of the model's memory for one thread, in tokens.
    pub window: u32,
    /// The largest context it may compact to: 200,000 tokens by default,
    /// settable between 100,000 and 1,000,000.
    pub compact_size: u32,
    pub endpoint: &'static str,
}

impl Provider {
    pub const ALL: [Provider; 13] = [
        Provider::Claude,
        Provider::Codex,
        Provider::OpenRouter,
        Provider::DeepSeek,
        Provider::Sol,
        Provider::Lumen,
        Provider::Verse,
        Provider::Halo,
        Provider::Kite,
        Provider::Lantern,
        Provider::Ember,
        Provider::Local,
        Provider::Custom,
    ];

    pub fn info(self) -> ProviderInfo {
        match self {
            Provider::Claude => ProviderInfo {
                label: "Claude",
                blurb: "Claude Code on this Mac, with your own sign-in",
                icon: Icon::Halo,
                tint: crate::theme::CLAY(),
                window: 200_000,
                compact_size: 200_000,
                endpoint: "claude (CLI)",
            },
            Provider::Codex => ProviderInfo {
                label: "Codex",
                blurb: "OpenAI's Codex on this Mac, with your own sign-in",
                icon: Icon::Verse,
                tint: BLUE(),
                window: 272_000,
                compact_size: 200_000,
                endpoint: "codex (CLI)",
            },
            Provider::OpenRouter => ProviderInfo {
                label: "OpenRouter",
                blurb: "Hosted models through your OpenRouter key, run by Claude Code",
                icon: Icon::Kite,
                tint: IRIS(),
                window: 200_000,
                compact_size: 200_000,
                endpoint: "openrouter.ai (API key)",
            },
            Provider::DeepSeek => ProviderInfo {
                label: "DeepSeek",
                blurb: "DeepSeek's models with your DeepSeek key, run by Claude Code",
                icon: Icon::Lantern,
                tint: LAUREL(),
                window: 128_000,
                compact_size: 128_000,
                endpoint: "api.deepseek.com (API key)",
            },
            Provider::Sol => ProviderInfo {
                label: "Sol",
                blurb: "Balanced flagship chat model",
                icon: Icon::Sol,
                tint: AMBER(),
                window: 200_000,
                compact_size: 200_000,
                endpoint: "sol.api",
            },
            Provider::Lumen => ProviderInfo {
                label: "Lumen",
                blurb: "Long documents, gentle tone",
                icon: Icon::Lumen,
                tint: crate::theme::mix(AMBER(), CREAM(), 0.25),
                window: 400_000,
                compact_size: 200_000,
                endpoint: "lumen.api",
            },
            Provider::Verse => ProviderInfo {
                label: "Verse",
                blurb: "Fast coding and refactors",
                icon: Icon::Verse,
                tint: BLUE(),
                window: 128_000,
                compact_size: 200_000,
                endpoint: "verse.api",
            },
            Provider::Halo => ProviderInfo {
                label: "Halo",
                blurb: "Slow, careful reasoning",
                icon: Icon::Halo,
                tint: IRIS(),
                window: 200_000,
                compact_size: 200_000,
                endpoint: "halo.api",
            },
            Provider::Kite => ProviderInfo {
                label: "Kite",
                blurb: "Small, quick, low cost",
                icon: Icon::Kite,
                tint: LAUREL(),
                window: 64_000,
                compact_size: 200_000,
                endpoint: "kite.api",
            },
            Provider::Lantern => ProviderInfo {
                label: "Lantern",
                blurb: "Reads pages and cites them",
                icon: Icon::Lantern,
                tint: crate::theme::CLAY(),
                window: 128_000,
                compact_size: 200_000,
                endpoint: "lantern.api",
            },
            Provider::Ember => ProviderInfo {
                label: "Ember",
                blurb: "Leans local, runs anywhere",
                icon: Icon::Ember,
                tint: crate::theme::mix(AMBER(), crate::theme::CLAY(), 0.5),
                window: 32_000,
                compact_size: 200_000,
                endpoint: "ember.api",
            },
            Provider::Local => ProviderInfo {
                label: "On this machine",
                blurb: "Detected local model server",
                icon: Icon::Local,
                tint: crate::theme::mix(LAUREL(), FOG(), 0.4),
                window: 16_000,
                compact_size: 200_000,
                endpoint: "127.0.0.1:11434",
            },
            Provider::Custom => ProviderInfo {
                label: "Your provider",
                blurb: "A provider you added: a hosted service or a model server on this Mac, run by Claude Code",
                icon: Icon::Custom,
                tint: crate::theme::mix(LAUREL(), FOG(), 0.4),
                window: 128_000,
                compact_size: 200_000,
                endpoint: "https://…",
            },
        }
    }

    pub fn label(self) -> &'static str {
        self.info().label
    }
    /// A real engine that runs on this Mac, as opposed to a scripted stand-in.
    pub fn is_real(self) -> bool {
        matches!(self, Provider::Claude | Provider::Codex | Provider::OpenRouter | Provider::DeepSeek | Provider::Custom)
    }
    /// Providers connected with an API key kept in the Keychain.
    pub fn key_provider(self) -> Option<crate::engines::keys::KeyProvider> {
        use crate::engines::keys::KeyProvider;
        match self {
            Provider::OpenRouter => Some(KeyProvider::OpenRouter),
            Provider::DeepSeek => Some(KeyProvider::DeepSeek),
            _ => None,
        }
    }
    /// The real engine behind this provider, if it is one.
    pub fn engine(self) -> Option<crate::engines::auth::EngineKind> {
        use crate::engines::auth::EngineKind;
        match self {
            Provider::Claude => Some(EngineKind::Claude),
            Provider::Codex => Some(EngineKind::Codex),
            _ => None,
        }
    }
    pub fn tint(self) -> Color32 {
        self.info().tint
    }
    pub fn icon(self) -> Icon {
        self.info().icon
    }
    pub fn window(self) -> u32 {
        self.info().window
    }

    pub fn from_index(i: usize) -> Provider {
        Provider::ALL[i % Provider::ALL.len()]
    }
}

/// The model's name, as a person would see it in a menu.
pub fn model_name(p: Provider) -> String {
    match p {
        Provider::Claude => "Claude Code default".into(),
        Provider::Codex => "Codex default".into(),
        Provider::OpenRouter => crate::engines::keys::KeyProvider::OpenRouter.default_model().into(),
        Provider::DeepSeek => crate::engines::keys::KeyProvider::DeepSeek.default_model().into(),
        Provider::Sol => "sol-large".into(),
        Provider::Lumen => "lumen-long".into(),
        Provider::Verse => "verse-code-1".into(),
        Provider::Halo => "halo-reason".into(),
        Provider::Kite => "kite-mini".into(),
        Provider::Lantern => "lantern-read".into(),
        Provider::Ember => "ember-small".into(),
        Provider::Local => "llama3.2:8b".into(),
        Provider::Custom => String::new(), // the person picks one from the provider's list
    }
}

/// A model server found on this machine. Detected at start-up by Rookery.
pub struct DetectedServer {
    pub name: &'static str,
    pub address: &'static str,
    pub models: usize,
    pub provider: Provider,
}
