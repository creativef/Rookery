//! Signing in and out of each engine, and checking who is signed in.

use super::*;

impl App {
    // ------------------------------------------------------------ sign-in

    pub fn auth_state(&self, kind: crate::engines::auth::EngineKind) -> crate::engines::auth::AuthState {
        self.auth
            .get(&kind)
            .cloned()
            .unwrap_or(crate::engines::auth::AuthState::Unknown)
    }

    /// Ask every engine whether it is installed and signed in.
    pub fn refresh_auth(&mut self) {
        for kind in crate::engines::auth::EngineKind::ALL {
            self.refresh_auth_one(kind);
        }
    }

    pub fn refresh_auth_one(&mut self, kind: crate::engines::auth::EngineKind) {
        if self.auth_checks.iter().any(|c| c.kind == kind) {
            return;
        }
        self.auth.insert(kind, crate::engines::auth::AuthState::Checking);
        self.auth_checks.push(crate::engines::auth::Check::start(kind));
    }

    /// Open the provider's own sign-in page through the engine's CLI.
    pub fn start_sign_in(&mut self, kind: crate::engines::auth::EngineKind, device_code: bool) {
        if let Some(mut old) = self.login.take() {
            old.cancel();
        }
        self.login_code.clear();
        match crate::engines::auth::Login::start(kind, device_code) {
            Ok(l) => {
                self.login = Some(l);
                self.say(format!("Finish signing in to {} in your browser", kind.company()));
            }
            Err(why) => self.say(why),
        }
    }

    pub fn cancel_sign_in(&mut self) {
        if let Some(l) = self.login.as_mut() {
            l.cancel();
        }
    }

    pub fn send_sign_in_code(&mut self) {
        let code = std::mem::take(&mut self.login_code);
        if code.trim().is_empty() {
            return;
        }
        if let Some(l) = self.login.as_mut() {
            l.send_code(&code);
        }
    }

    pub fn sign_out(&mut self, kind: crate::engines::auth::EngineKind) {
        self.auth_checks.retain(|c| c.kind != kind);
        self.auth.insert(kind, crate::engines::auth::AuthState::Checking);
        self.auth_checks
            .push(crate::engines::auth::Check::sign_out_then_check(kind));
    }

    /// Take in finished status checks and sign-ins. Called every frame.
    pub fn poll_auth(&mut self) {
        let mut done = Vec::new();
        self.auth_checks.retain(|c| match c.poll() {
            Some(state) => {
                done.push((c.kind, state));
                false
            }
            None => true,
        });
        for (kind, state) in done {
            self.auth.insert(kind, state);
        }

        let mut finished = None;
        if let Some(l) = self.login.as_mut() {
            l.poll();
            if let Some(ok) = l.finished {
                finished = Some((l.kind, ok));
            }
        }
        if let Some((kind, ok)) = finished {
            self.login = None;
            self.login_code.clear();
            self.refresh_auth_one(kind);
            if ok {
                self.say(format!("Signed in to {}", kind.display()));
            } else {
                self.say(format!("{} sign-in didn't finish", kind.display()));
            }
        }

        // First run: if no engine is signed in, start on the Engines screen.
        // (The first-run welcome does this job itself, so wait until it's done.)
        if !self.auth_routed
            && self.onboarded
            && crate::engines::auth::EngineKind::ALL
                .iter()
                .all(|k| self.auth_state(*k).is_settled())
        {
            self.auth_routed = true;
            let any = crate::engines::auth::EngineKind::ALL
                .iter()
                .any(|k| self.auth_state(*k).is_signed_in());
            if !any {
                self.tab = Tab_::Settings;
                self.say("Sign in to Claude or Codex to get started");
            }
        }
    }

}

#[cfg(test)]
mod key_provider_tests {
    use super::*;
    use crate::engines::keys::{self, KeyProvider};
    use crate::providers::Provider;

    #[test]
    fn an_openrouter_agent_without_a_key_pauses_and_says_how_to_fix_it() {
        keys::remove(KeyProvider::OpenRouter);
        let mut app = App::demo();
        app.show_placeholders = true;
        let i = 0;
        app.agents[i].provider = Provider::OpenRouter;
        app.agents[i].model = "anthropic/claude-sonnet-5".into();
        app.agents[i].session = SessionState::Working;
        app.agents[i].queue.clear();
        app.agents[i].queue.push(QueueItem { id: 77, text: "hi".into(), state: QueueState::Running, added: "now".into(), ..Default::default() });
        app.start_next_run(i);
        assert!(app.runs.is_empty(), "nothing starts without a key");
        assert!(app.agents[i].session == SessionState::Paused);
        assert!(app.agents[i].queue[0].state == QueueState::Waiting);
        assert!(app.agents[i].messages.last().unwrap().text.contains("Settings"));
    }

    #[test]
    fn saving_a_key_marks_the_provider_connected_and_clears_the_field() {
        let mut app = App::demo();
        app.key_input.insert(KeyProvider::DeepSeek, "sk-0123456789abcdefXYZ".into());
        let before = app.connected_count();
        app.save_key(KeyProvider::DeepSeek);
        assert!(app.has_key(KeyProvider::DeepSeek));
        assert_eq!(app.connected_count(), before + 1);
        assert!(app.key_input.get(&KeyProvider::DeepSeek).is_none());
        let json = crate::persist::snapshot_json(&app);
        assert!(!json.contains("sk-0123456789abcdefXYZ"), "the key never goes in the save file");
        app.remove_key(KeyProvider::DeepSeek);
        assert!(!app.has_key(KeyProvider::DeepSeek));
    }

    #[test]
    fn key_providers_keep_the_typed_model() {
        assert_eq!(pick_model(Provider::OpenRouter, " anthropic/claude-sonnet-5 "), "anthropic/claude-sonnet-5");
        assert_eq!(pick_model(Provider::OpenRouter, ""), "~anthropic/claude-sonnet-latest");
        assert_eq!(pick_model(Provider::Claude, "claude-opus-5-5"), "claude-opus-5-5");
        assert_eq!(pick_model(Provider::Claude, ""), "Claude Code default");
        assert_eq!(chosen_model(Provider::Claude, "Claude Code default"), None);
        assert_eq!(chosen_model(Provider::Codex, "gpt-6.3-astra").as_deref(), Some("gpt-6.3-astra"));
    }
}
