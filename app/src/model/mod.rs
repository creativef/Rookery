// Rookery — the state of the app, and a small local simulation of what the
// original does over the network.
//
// Agents on a real engine (Claude, Codex) run through that engine's CLI; see
// `engines/`. Agents on a scripted stand-in reply from a local script, and
// only while the "show scripted stand-ins" setting is on.

mod actions;
mod app;
mod attachments;
mod demo;
pub(crate) mod engine_run;
mod runtime;
mod signin;
mod types;

pub use app::*;
pub use attachments::*;
use demo::*;
pub use types::*;
