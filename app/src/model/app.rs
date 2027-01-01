//! The whole app's state, and the small helpers every screen uses.

use crate::providers::DetectedServer;

use super::*;

// ---------------------------------------------------------------- app

/// The longest a shared note may be, in letters.
pub const SHARED_NOTE_MAX: usize = 1500;

pub struct App {
    pub agents: Vec<Agent>,
    pub channels: Vec<Channel>,
    pub browser: Browser,
    pub tab: Tab_,
    pub selected: usize,
    pub selected_channel: usize,
    pub search: String,
    /// The message being written in the shared channel room, kept apart from
    /// the one-to-one agent composer.
    pub channel_composer: String,
    /// Files picked for the message being written. A draft holds up
    /// to 50 and a single message 10.
    pub pending: Vec<Attachment>,
    pub draft: Draft,
    pub servers: Vec<DetectedServer>,
    pub routines: Vec<Routine>,
    pub library: Vec<LibraryItem>,
    /// Workflows: steps across agents that really run (see flow.rs).
    pub flows: Vec<crate::flow::Flow>,
    /// Which workflow is open, and which of its steps is selected (0 = none).
    pub flow_sel: usize,
    pub flow_step_sel: u64,
    /// Replies collected for the queue items a workflow is waiting on.
    pub flow_jobs: std::collections::HashMap<u64, crate::flow::JobOut>,
    /// The text typed into "Run with…" before starting a workflow.
    pub flow_input: String,
    /// Why the last Run was refused, shown under the button.
    pub flow_refused: Vec<String>,
    /// A link being dragged out of a step's port.
    pub flow_drag_from: Option<u64>,
    /// A workflow waiting for "Delete" to be confirmed.
    pub confirm_flow_delete: Option<usize>,
    /// How far the workflow canvas has been dragged (x, y).
    pub flow_pan: (f32, f32),
    /// The routine being made or edited on the Schedule page.
    pub routine_form: Option<Routine>,
    pub confirm_routine_delete: Option<u64>,
    /// Room messages waiting on an agent: queue item -> (channel, agent).
    pub room_jobs: std::collections::HashMap<u64, (u64, u64)>,
    /// Room jobs whose wait (paused or held agent) the room was told about.
    pub room_wait_told: std::collections::HashSet<u64>,
    /// Why the last message in a room was not sent: (room id, reason), shown
    /// under its message box until the next send.
    pub room_send_error: Option<(u64, String)>,
    /// Files waiting in the room's message box (not saved: they point at
    /// files on disk), and one that looks secret, waiting for a yes.
    pub room_pending: Vec<Attachment>,
    pub room_secret_ask: Option<Attachment>,
    /// The room's side panel shows its files instead of the board.
    pub files_open: bool,
    /// The "new room" form, when open: name, topic, members.
    /// The new-room / edit-room sheet, while open.
    pub room_form: Option<crate::room::RoomForm>,
    /// Whether the room's board is shown beside the chat.
    pub board_open: bool,
    /// What each run used, a row per day, agent and model (Usage page).
    pub spend: Vec<crate::spend::Row>,
    /// The first day anything was recorded.
    pub spend_since: Option<i64>,
    /// What the person's plans cost a month, by provider ("Claude", "Codex").
    pub plan_fees: std::collections::BTreeMap<String, f64>,
    /// Tests only: record on this day instead of today.
    pub spend_day_override: Option<i64>,
    /// Skills each running agent opened during its current run.
    pub run_skills: std::collections::HashMap<u64, Vec<String>>,
    /// Noticing a job that goes nowhere: the person's settings, and each
    /// running job's recent history (not saved).
    pub stuck: crate::stuck::Prefs,
    /// Brand voices, the default, and who picked which.
    pub voice: crate::voice::Store,
    pub stuck_watch: std::collections::HashMap<u64, crate::stuck::Watch>,
    /// What each agent is really doing, from its engine's events, for the
    /// house (not saved).
    pub activity: crate::activity::Board,
    /// The Usage page's choices: agent, days, cost or tokens, breakdown.
    pub usage_ui: crate::usage::UsageUi,
    /// The Work page's filters and focus (not saved).
    pub work: crate::work::WorkUi,
    /// The board's own controls: new-note text, the note being edited.
    pub board_ui: crate::board::BoardUi,
    /// The socket agents' tools reach Rookery through, once started.
    pub bridge: Option<crate::bridge::Bridge>,
    pub bridge_error: Option<String>,
    /// Each agent's secret for the bridge: token -> agent id.
    pub agent_tokens: std::collections::HashMap<String, u64>,
    /// Messages between agents in flight: queue item -> the message.
    pub mail_jobs: std::collections::HashMap<u64, crate::mail::Mail>,
    /// Messages to several agents, whose answers go back together.
    pub mail_groups: std::collections::HashMap<u64, crate::mail::MailGroup>,
    /// Agents woken by a board comment: queue item -> the wake.
    /// What each live job touches (taking turns on shared folders).
    pub job_places: std::collections::HashMap<u64, Vec<std::path::PathBuf>>,
    pub comment_jobs: std::collections::HashMap<u64, crate::talk::CommentJob>,
    /// Memory changes agents made during a run, kept when it ends well.
    pub memory_pending: std::collections::HashMap<u64, Vec<(crate::memory::Owner, crate::memory::Op)>>,
    /// The background memory review running now, if any (one at a time).
    pub review: Option<crate::memory::Review>,
    /// What agents learned from the person, and the signals still to check.
    pub learn: crate::lessons::Store,
    /// A learning check in flight.
    pub lesson_check: Option<crate::lessons::Check>,
    /// Review each agent's memory every N turns of its own chat (0: off).
    pub review_every: u32,
    /// Safety copies of an agent's folder kept, newest first (changes.rs).
    pub snapshot_keep: usize,
    /// What each job used, tied to its answer (spend.rs).
    pub job_costs: Vec<crate::spend::JobCost>,
    /// Routines also run while the app is closed (helper.rs).
    pub bg_routines: bool,
    /// MCP servers the person added for agents and rooms (connectors.rs).
    pub connectors: Vec<crate::connectors::Connector>,
    /// Folder watches and the webhook server (triggers.rs), while open.
    pub watching: crate::triggers::Watching,
    /// A workflow file read and waiting for the person's yes.
    pub flow_import: Option<crate::flowshare::ImportPlan>,
    /// The webhook's port, kept so its address stays the same.
    pub hook_port: u16,
    /// Notes every agent reads (Settings > General).
    pub about_me: String,
    pub project_facts: String,
    /// Reviews that failed, for Diagnostics.
    pub memory_log: Vec<String>,
    /// Browser calls waiting for the person (sign-ins, new sites).
    pub browser_waits: Vec<crate::browsing::Wait>,
    /// Agents whose current run has its browser.
    pub browser_runs: std::collections::HashSet<u64>,
    /// Sites the person allowed once, for each agent's current run.
    pub browser_allowed: std::collections::HashMap<u64, Vec<String>>,
    /// What the brief says about the browser for each agent's current run.
    pub browser_notes: std::collections::HashMap<u64, String>,
    /// Screenshot thumbnails on the Browser page.
    pub browser_thumbs: std::collections::HashMap<u64, (std::path::PathBuf, Option<std::time::SystemTime>, egui::TextureHandle)>,
    /// The agent whose browser profile is about to be cleared (confirm first).
    pub browser_clear: Option<u64>,
    /// New-login fields in an agent's browser settings: name, value.
    pub login_input: (String, String),
    pub site_input: String,
    /// The Memory tab's new-fact field, and the memory being edited.
    pub memory_input: String,
    pub memory_edit: Option<(u64, String)>,
    pub show_archived: bool,
    pub toast: Option<(String, f32)>,
    pub tick: u64,
    pub acc: f32,
    pub rand: u64,
    pub app_name: String,
    pub right_tab: usize,
    pub show_diag: bool,
    pub show_names: bool,
    /// First-run welcome has been dismissed.
    pub onboarded: bool,
    /// Which page of the first-run welcome is showing (0 providers, 1 first agent).
    pub onboard_step: usize,
    /// Calm motion: no spinning or typing animation.
    pub calm: bool,
    /// Agent faces blink and look around.
    pub moving_faces: bool,
    /// Snow in winter and lights on the roof in December, by the calendar.
    pub seasons: bool,
    /// Providers the person added (hosted or on this Mac).
    pub custom_providers: Vec<crate::catalog::CustomProvider>,
    /// Model lists, fetched in the background.
    pub catalog: crate::catalog::Catalog,
    /// The add-a-provider form in Settings.
    pub provider_form: crate::catalog::Form,
    /// What's typed in a model picker's search box.
    pub model_search: String,
    /// The person showed or hid the agent details pane (None: by window size).
    pub side_pane: Option<bool>,
    /// The window is wide enough for the details pane (set while drawing).
    pub side_room: bool,
    /// Which events post a Mac notification.
    pub notices: crate::notify::Prefs,
    /// The last few notifications posted (shown in Settings).
    pub banners: Vec<crate::notify::Sent>,
    /// Rookery is the front window (set every frame).
    pub focused: bool,
    /// The composer sends on Cmd+Enter, and Enter makes a new line.
    pub send_with_cmd: bool,
    /// Interface size (1.0 is 100%).
    pub zoom: f32,
    /// Text size in percent (100 is the designed size).
    pub text_size: u32,
    /// How conversations are saved (the Save button's last choices).
    pub export: crate::export::Prefs,
    /// The person's own theme (used when appearance is Custom).
    pub palette: crate::theme::Palette,
    /// Index into theme::ACCENTS.
    pub accent: usize,
    /// Light, dark, or follow the Mac.
    pub appearance: crate::theme::Appearance,
    /// Which section of Settings is open.
    pub settings_section: usize,
    /// All agents together, dollars a day (None: no overall limit).
    pub overall_usd: Option<f64>,
    pub settings_query: String,
    /// Which key providers have a key saved in the Keychain (never the key).
    pub keys_saved: Vec<crate::engines::keys::KeyProvider>,
    /// Skills found on this Mac (read from disk, not saved).
    pub skills: Vec<crate::skills::Skill>,
    pub skills_scanned: bool,
    /// The "new skill" form, while open.
    pub skill_form: Option<SkillForm>,
    /// A skill waiting on "move to Trash?", by folder name.
    pub confirm_trash: Option<String>,
    /// The key being typed into Settings, cleared as soon as it's saved.
    pub key_input: std::collections::HashMap<crate::engines::keys::KeyProvider, String>,
    /// Compact rows in the agent list.
    pub compact: bool,
    /// Command palette overlay state (transient, not saved).
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_sel: usize,
    pub palette_focus: bool,
    pub seed_counter: u64,
    /// The highest agent id ever handed out (ids are never used twice).
    pub agent_ids_used: u64,
    /// Real engine runs in progress, keyed by agent id: the run and the id of
    /// the reply message it is writing into (0 = none yet).
    pub runs: std::collections::HashMap<u64, (crate::engines::Run, u64)>,
    /// Agents whose own model hit a limit: new jobs go to a backup until then.
    pub backup_cooldown: std::collections::HashMap<u64, i64>,
    /// When the limit a running job met resets, as its engine said (job -> time).
    pub limit_resets: std::collections::HashMap<u64, i64>,
    /// The doctor's last look at this Mac (Settings > This Mac).
    pub doctor: Option<Vec<crate::doctor::Check>>,
    /// Projects led by a chief of staff (projects.rs).
    pub projects: crate::projects::Store,
    /// Night shifts, live and finished (nightshift.rs).
    pub shifts: Vec<crate::nightshift::Shift>,
    /// The Night shift window's form and which shift it shows.
    pub shift_setup: crate::nightshift::Setup,
    /// `caffeinate` while a night shift has work due.
    pub awake: Option<std::process::Child>,
    /// A model for one job only (a night shift task's): queue item -> model.
    pub job_models: std::collections::HashMap<u64, String>,
    /// A dollar ceiling for one job's run (a night shift task's share),
    /// passed to engines that take one (Claude Code's --max-budget-usd).
    pub job_budgets: std::collections::HashMap<u64, f64>,
    /// Notes the person must read (the data folder moved, an agent given a
    /// new id, the helper couldn't be updated): shown in full under the top
    /// bar, one at a time, until dismissed. Saved, so a quit doesn't lose them.
    pub notes: Vec<String>,
    /// The house's own frame-to-frame state (never saved).
    pub house: crate::home::HouseUi,
    /// Values a newer Rookery saved that this one doesn't know: read as their
    /// defaults, and put back in place on every save.
    pub newer_values: Vec<crate::lenient::Fallback>,
    /// Second opinions, open and done (secondop.rs).
    pub reviews: Vec<crate::secondop::Review>,
    /// The menu bar's small window: open, under which point, and whether it
    /// has had focus yet (it closes when it loses it).
    pub perch_open: bool,
    pub perch_at: Option<(f32, f32)>,
    pub perch_seen_focus: bool,
    /// Show the small window inside the main one (pictures only).
    pub perch_picture: bool,
    /// Agents whose browser the person is watching live, or holding.
    pub browser_watch: std::collections::HashSet<u64>,
    pub browser_control: std::collections::HashSet<u64>,
    /// Sites whose human check the person has already seen in a run.
    pub browser_checked: std::collections::HashMap<u64, Vec<String>>,
    /// Runs that have read mail, events or files from outside: from then
    /// on, anything that could carry them out asks the person.
    pub addon_read: std::collections::HashSet<u64>,
    /// Add-on tests and sign-ins running in the background.
    pub addon_jobs: Vec<crate::addons::Job>,
    /// Live pages, newest last.
    pub pages: Vec<crate::pages::Page>,
    /// Teaching an agent by showing it (one at a time; never saved to disk).
    pub teaching: Option<crate::showme::Teaching>,
    /// Rookery's own connection to that agent's browser while it records.
    pub recorder: Option<crate::showme::Recorder>,
    /// What's being tried for projects that wait for a yes.
    pub tool_tries: crate::project_try::Tries,
    /// Pages' add-on reads, answering in the background.
    pub page_jobs: Vec<crate::pages::PageJob>,
    /// Page buttons waiting on an add-on: (page, block, add-on, tool, answer).
    #[allow(clippy::type_complexity)]
    pub button_jobs: Vec<(u64, u64, u64, String, std::sync::mpsc::Receiver<Result<String, String>>)>,
    /// What a page's button last said, by (page, block).
    pub button_said: std::collections::HashMap<(u64, u64), String>,
    /// The safety check on show (a skill being added, or one checked).
    pub scan_review: Option<ScanReview>,
    /// Each skill's last check, by folder: its fingerprint and what it found.
    pub skill_checks: std::collections::HashMap<String, (u64, crate::skillscan::Report)>,
    /// What we know about each real engine's sign-in.
    pub auth: std::collections::HashMap<crate::engines::auth::EngineKind, crate::engines::auth::AuthState>,
    /// Sign-in status checks running in the background.
    pub auth_checks: Vec<crate::engines::auth::Check>,
    /// A sign-in in progress (the provider's page is open in the browser).
    pub login: Option<crate::engines::auth::Login>,
    /// What the person typed into the "paste code" box during a sign-in.
    pub login_code: String,
    /// An agent waiting on the "delete for good?" question, by id.
    pub confirm_delete: Option<u64>,
    /// The first-run check (open on Engines if nothing is signed in) is done.
    pub auth_routed: bool,
    /// Show the scripted stand-in engines and let their demo agents run.
    pub show_placeholders: bool,
}

pub(super) fn lcg(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state >> 33
}

impl App {
    /// A clean workspace: no agents, channels or jobs. Onboarding makes the
    /// first agent.
    pub fn new() -> App {
        let mut a = App::demo();
        a.clear_demo();
        a
    }

    /// Take out everything the demo seeded.
    pub fn clear_demo(&mut self) {
        self.agents.clear();
        self.channels.clear();
        self.browser.tabs.clear();
        self.browser.steps.clear();
        self.browser.history.clear();
        self.browser.hist_pos = 0;
        self.browser.active = 0;
        self.browser.handed_to = None;
        self.browser.address.clear();
        self.servers.clear();
        self.library.clear();
        self.routines.clear();
        self.pending.clear();
        self.selected = 0;
        self.selected_channel = 0;
    }

    /// Remove the demo agents (on scripted stand-in engines) from a saved
    /// workspace, with the channels and routines that only they used.
    pub fn remove_stand_ins(&mut self) -> usize {
        let gone: Vec<u64> = self.agents.iter().filter(|a| !a.provider.is_real()).map(|a| a.id).collect();
        if gone.is_empty() {
            return 0;
        }
        self.agents.retain(|a| a.provider.is_real());
        self.channels.retain(|c| c.members.iter().any(|m| !gone.contains(m)));
        for c in &mut self.channels {
            c.members.retain(|m| !gone.contains(m));
            if c.owner.map(|o| gone.contains(&o)).unwrap_or(false) {
                c.owner = None;
            }
        }
        self.routines.retain(|r| r.flow_id.is_some() || !gone.contains(&r.agent_id));
        self.browser = App::new().browser;
        self.library.retain(|l| l.installed);
        self.selected = 0;
        self.selected_channel = 0;
        gone.len()
    }

}

impl App {
    // ------------------------------------------------------------ helpers

    pub fn visible_agents(&self) -> Vec<usize> {
        let q = self.search.to_lowercase();
        let mut v: Vec<usize> = self
            .agents
            .iter()
            .enumerate()
            .filter(|(_, a)| !a.archived)
            .filter(|(_, a)| {
                q.is_empty()
                    || a.name.to_lowercase().contains(&q)
                    || a.handle.contains(&q)
                    || a.role.to_lowercase().contains(&q)
                    || a.provider.label().to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        // pinned agents first; the sort is stable, so the rest keep their order
        v.sort_by_key(|i| !self.agents[*i].pinned);
        v
    }

    /// Archived agents, for the list under the main one.
    pub fn archived_agents(&self) -> Vec<usize> {
        (0..self.agents.len()).filter(|i| self.agents[*i].archived).collect()
    }

    pub fn has_key(&self, kind: crate::engines::keys::KeyProvider) -> bool {
        self.keys_saved.contains(&kind)
    }

    /// Save the typed key to the Keychain and clear the field.
    pub fn save_key(&mut self, kind: crate::engines::keys::KeyProvider) {
        let typed = self.key_input.remove(&kind).unwrap_or_default();
        match crate::engines::keys::save(kind, &typed) {
            Ok(()) => {
                if !self.keys_saved.contains(&kind) {
                    self.keys_saved.push(kind);
                }
                self.say(format!("{} key saved in the Keychain", kind.display()));
            }
            Err(e) => {
                self.key_input.insert(kind, typed);
                self.say(e);
            }
        }
    }

    pub fn remove_key(&mut self, kind: crate::engines::keys::KeyProvider) {
        crate::engines::keys::remove(kind);
        self.keys_saved.retain(|k| *k != kind);
        self.say(format!("{} key removed", kind.display()));
    }

    /// Providers ready to use: signed-in CLIs plus saved keys.
    pub fn connected_count(&self) -> usize {
        crate::engines::auth::EngineKind::ALL
            .iter()
            .filter(|k| self.auth_state(**k).is_signed_in())
            .count()
            + self.keys_saved.len()
            + self.custom_providers.len()
    }

    pub fn toggle_pin(&mut self, idx: usize) {
        let a = &mut self.agents[idx];
        a.pinned = !a.pinned;
        let msg = if a.pinned { "Pinned to the top" } else { "Unpinned" };
        self.say(msg);
    }

    pub fn toggle_unread(&mut self, idx: usize) {
        let a = &mut self.agents[idx];
        a.unread = if a.unread > 0 { 0 } else { 1 };
    }

    /// Mute means no "finished" notice for this agent; work still runs.
    pub fn toggle_mute(&mut self, idx: usize) {
        let a = &mut self.agents[idx];
        a.notify = !a.notify;
        let msg = if a.notify { "Notices back on" } else { "Muted: no notices from this agent" };
        self.say(msg);
    }

    /// A copy with the same set-up and an empty history. Never copies the
    /// engine's conversation, the queue or any one-run permission.
    pub fn duplicate_agent(&mut self, idx: usize) {
        let id = self.new_agent_id();
        let src = &self.agents[idx];
        let base = format!("{} copy", src.name);
        let mut name = base.clone();
        let mut n = 2;
        while self.agents.iter().any(|a| a.name == name) {
            name = format!("{base} {n}");
            n += 1;
        }
        let mut a = src.clone();
        a.id = id;
        a.handle = format!("@{}", name.to_lowercase().replace(' ', "-"));
        a.name = name.clone();
        a.messages.clear();
        a.queue.clear();
        a.queue_paused = false;
        a.session = SessionState::Ready;
        a.turns = 0;
        a.work_ticks = 0;
        a.unread = 0;
        a.context_used = 0;
        a.compacted = 0;
        a.last_compacted = None;
        a.compaction_pending = false;
        a.archived = false;
        a.pinned = false;
        a.files.clear();
        a.draft.clear();
        a.parts.clear();
        a.reactions.clear();
        a.threads.clear();
        a.convos.clear();
        a.convo = 0;
        a.convo_title.clear();
        a.retell = false;
        a.engine_session = None;
        a.room_sessions.clear();
        a.prompts.clear();
        a.grants.clear();
        self.agents.insert(idx + 1, a);
        if self.selected > idx {
            self.selected += 1;
        }
        self.say(format!("Made \u{201c}{name}\u{201d}"));
    }

    /// Archive hides an agent from the list and stops its work; history is kept.
    pub fn set_archived(&mut self, idx: usize, archived: bool) {
        if archived {
            let id = self.agents[idx].id;
            if let Some((mut run, _)) = self.runs.remove(&id) {
                run.stop();
                self.changes_done(id, None);
            }
            let a = &mut self.agents[idx];
            if a.session == SessionState::Working {
                a.session = SessionState::Paused;
                for q in a.queue.iter_mut() {
                    if q.state == QueueState::Running {
                        q.state = QueueState::Waiting;
                    }
                }
            }
            a.pinned = false;
        }
        self.agents[idx].archived = archived;
        if archived && self.selected == idx {
            if let Some(&next) = self.visible_agents().first() {
                self.selected = next;
            }
        }
        let name = self.agents[idx].name.clone();
        self.say(if archived { format!("Archived {name}") } else { format!("Restored {name}") });
    }

    /// Delete for good: stops its work and removes it and its history.
    /// Refuses to remove the last agent, so the app always has one to show.
    pub fn delete_agent(&mut self, idx: usize) -> bool {
        if self.agents.len() <= 1 || idx >= self.agents.len() {
            return false;
        }
        let id = self.agents[idx].id;
        if let Some((mut run, _)) = self.runs.remove(&id) {
            run.stop();
        }
        let a = self.agents.remove(idx);
        self.routines.retain(|r| r.agent_id != id);
        // what it learned from the person goes too (what they shared stays)
        self.forget_lessons_of(id);
        // its undo copies go too: nothing could open them again
        crate::changes::forget_agent(id);
        // and its browser (signed-in profile, downloads) and saved logins
        for name in &a.browser_logins {
            crate::engines::keys::remove_login(id, name);
        }
        let _ = std::fs::remove_dir_all(crate::engines::browser::home(id));
        crate::engines::browser::remove_secrets(id);
        if self.selected > idx || self.selected >= self.agents.len() {
            self.selected = self.selected.saturating_sub(1);
        }
        if self.agents[self.selected].archived {
            if let Some(&next) = self.visible_agents().first() {
                self.selected = next;
            }
        }
        self.say(format!("Deleted {}", a.name));
        true
    }
    /// A fresh agent id: above every id ever handed out, and above every id
    /// anything still refers to (spend, routines, rooms, reviews, shifts,
    /// connectors, undo copies, browser profiles), so nothing left over from
    /// a deleted agent can ever belong to a new one.
    pub fn new_agent_id(&mut self) -> u64 {
        let id = self.highest_agent_id() + 1;
        self.agent_ids_used = id;
        id
    }

    fn highest_agent_id(&self) -> u64 {
        let mut ids: Vec<u64> = vec![self.agent_ids_used];
        ids.extend(self.agents.iter().map(|a| a.id));
        ids.extend(self.spend.iter().map(|r| r.agent_id));
        ids.extend(self.job_costs.iter().map(|j| j.agent_id));
        ids.extend(self.routines.iter().map(|r| r.agent_id));
        ids.extend(self.channels.iter().flat_map(|c| c.members.iter().copied()));
        ids.extend(self.connectors.iter().flat_map(|c| c.agents.iter().copied()));
        ids.extend(self.reviews.iter().flat_map(|r| [r.author, r.reviewer]));
        ids.extend(self.shifts.iter().flat_map(|s| std::iter::once(s.lead).chain(s.tasks.iter().map(|t| t.owner))));
        for dir in [crate::engines::browser::browsers_dir(), crate::changes::root_dir()] {
            if let Ok(rd) = std::fs::read_dir(dir) {
                ids.extend(rd.flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.parse::<u64>().ok())));
            }
        }
        ids.into_iter().max().unwrap_or(0)
    }

    /// After loading: raise the high-water mark over every id in sight, and
    /// untangle agents saved with one id between them. The first keeps the
    /// id and all that hangs off it; each later one gets a new id and starts
    /// with no browser and no saved logins, since which of them owned those
    /// can't be told.
    pub fn settle_agent_ids(&mut self) {
        self.agent_ids_used = self.highest_agent_id();
        let mut seen = std::collections::HashSet::new();
        let mut moved = Vec::new();
        for i in 0..self.agents.len() {
            if seen.insert(self.agents[i].id) {
                continue;
            }
            let old = self.agents[i].id;
            let id = self.new_agent_id();
            let a = &mut self.agents[i];
            a.id = id;
            a.browser_logins.clear();
            moved.push((i, old));
        }
        for (i, old) in moved {
            let other = self.agents.iter().find(|a| a.id == old).map(|a| a.name.clone()).unwrap_or_default();
            let note = format!("{} shared its id ({old}) with {other}, so it has a new id now. {other} keeps the browser, saved logins and history tied to that id; this agent starts with no browser and no saved logins. Its chat is unchanged.", self.agents[i].name);
            self.push_engine_message(i, Speaker::System, MsgKind::Note, note.clone());
            self.note_for_you(note);
        }
    }

    pub fn agent_by_id(&self, id: u64) -> Option<&Agent> {
        self.agents.iter().find(|a| a.id == id)
    }
    pub fn running_count(&self) -> usize {
        self.agents
            .iter()
            .filter(|a| a.session == SessionState::Working)
            .count()
    }
    pub fn total_waiting(&self) -> usize {
        self.agents.iter().map(|a| a.waiting()).sum()
    }
    /// A short notice ("Saved"): a few seconds in the top bar.
    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), 0.0));
    }

    /// A note the person must read: it waits in full under the top bar
    /// until dismissed, after any already waiting (the same one isn't
    /// queued twice).
    pub fn note_for_you(&mut self, text: impl Into<String>) {
        let t = text.into();
        if !self.notes.contains(&t) {
            self.notes.push(t);
        }
    }

    /// The local time now, as HH:MM.
    pub(crate) fn now_label(&self) -> String {
        let t = crate::routines::local(crate::routines::now());
        format!("{:02}:{:02}", t.hour, t.min)
    }

}

#[cfg(test)]
mod agent_menu_tests {
    use super::*;

    #[test]
    fn duplicate_copies_setup_not_history_or_grants() {
        let mut app = App::demo();
        app.agents[0].grants.push("Bash(npm test)".into());
        app.agents[0].engine_session = Some("abc".into());
        let n = app.agents.len();
        let name = app.agents[0].name.clone();
        app.duplicate_agent(0);
        assert_eq!(app.agents.len(), n + 1);
        let c = &app.agents[1];
        assert_eq!(c.name, format!("{name} copy"));
        assert!(c.messages.is_empty() && c.queue.is_empty() && c.grants.is_empty());
        assert!(c.engine_session.is_none());
        assert!(c.permission == app.agents[0].permission);
        assert_eq!(c.instructions, app.agents[0].instructions);
        let ids: std::collections::HashSet<u64> = app.agents.iter().map(|a| a.id).collect();
        assert_eq!(ids.len(), app.agents.len(), "ids stay unique");
        app.duplicate_agent(0);
        assert_eq!(app.agents[1].name, format!("{name} copy 2"));
    }

    #[test]
    fn pinned_agents_come_first_and_archived_are_hidden() {
        let mut app = App::demo();
        app.toggle_pin(3);
        assert_eq!(app.visible_agents()[0], 3);
        app.set_archived(2, true);
        assert!(!app.visible_agents().contains(&2));
        assert_eq!(app.archived_agents(), vec![2]);
        app.set_archived(2, false);
        assert!(app.visible_agents().contains(&2));
    }

    #[test]
    fn archiving_the_selected_agent_moves_the_selection() {
        let mut app = App::demo();
        app.selected = 1;
        app.set_archived(1, true);
        assert_ne!(app.selected, 1);
        assert!(!app.agents[app.selected].archived);
    }

    #[test]
    fn delete_keeps_selection_on_the_same_agent_and_never_removes_the_last() {
        let mut app = App::demo();
        app.selected = 2;
        let keep = app.agents[2].id;
        assert!(app.delete_agent(0));
        assert_eq!(app.agents[app.selected].id, keep);
        while app.agents.len() > 1 {
            assert!(app.delete_agent(0));
        }
        assert!(!app.delete_agent(0));
        assert_eq!(app.agents.len(), 1);
    }

    #[test]
    fn a_deleted_agents_undo_copies_go_with_it() {
        let root = std::env::temp_dir().join(format!("rookery-del-snap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        crate::changes::set_root(root.clone());
        let work = root.join("work");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join("a.txt"), "x").unwrap();
        let mut app = App::demo();
        let id = app.agents[0].id;
        crate::changes::begin(id, 1, &work, 20);
        assert!(root.join(id.to_string()).exists());
        assert!(app.delete_agent(0));
        assert!(!root.join(id.to_string()).exists(), "its safety copies are gone with it");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn every_agent_gets_its_own_id_and_no_id_is_ever_handed_out_twice() {
        let mut app = App::demo();
        app.draft.name = "One".into();
        app.add_agent_from_draft();
        let one = app.agents.len() - 1;
        app.duplicate_agent(one);
        app.draft.name = "Two".into();
        app.add_agent_from_draft();
        let mut seen = std::collections::HashSet::new();
        assert!(app.agents.iter().all(|a| seen.insert(a.id)), "a new agent took a copy's id");
        // the highest id, deleted: neither a copy nor a new agent gets it back
        let top = (0..app.agents.len()).max_by_key(|&i| app.agents[i].id).unwrap();
        let gone = app.agents[top].id;
        assert!(app.delete_agent(top));
        app.duplicate_agent(0);
        app.draft.name = "Three".into();
        app.add_agent_from_draft();
        assert!(app.agents.iter().all(|a| a.id != gone), "the deleted agent's id came back");
        // nor after a save and a restart
        let mut back = App::demo();
        crate::persist::apply_json(&mut back, &crate::persist::snapshot_json(&app));
        let top = back.agents.iter().map(|a| a.id).max().unwrap();
        let top_i = back.agents.iter().position(|a| a.id == top).unwrap();
        assert!(back.delete_agent(top_i));
        back.duplicate_agent(0);
        assert!(back.agents.iter().all(|a| a.id != top), "an id came back after a restart");
    }

    #[test]
    fn a_deleted_agents_browser_and_saved_logins_go_with_it() {
        let mut app = App::demo();
        let i = 1;
        // an id no other test's browser uses (they share one scratch folder)
        app.agents[i].id = 900_001;
        let id = app.agents[i].id;
        app.add_browser_login(id, "shop password", "s3cret-V4lue!").unwrap();
        let home = crate::engines::browser::home(id);
        std::fs::create_dir_all(home.join("profile")).unwrap();
        std::fs::write(home.join("profile").join("Cookies"), "signed in").unwrap();
        assert!(app.delete_agent(i));
        assert!(!home.exists(), "its browser profile is gone");
        assert!(crate::engines::keys::load_login(id, "SHOP_PASSWORD").is_none(), "its saved login is gone");
    }

    #[test]
    fn a_saved_workspace_with_two_agents_on_one_id_is_untangled_on_load() {
        let mut app = App::demo();
        let shared = app.agents[0].id;
        app.agents[1].id = shared;
        app.agents[1].browser_logins = vec!["SHOP_PASSWORD".into()];
        let second = app.agents[1].name.clone();
        let json = crate::persist::snapshot_json(&app);
        let mut back = App::demo();
        crate::persist::apply_json(&mut back, &json);
        assert_eq!(back.agents[0].id, shared, "the first keeps its id and what hangs off it");
        assert_ne!(back.agents[1].id, shared, "the later one gets a new id");
        assert!(back.agents[1].browser_logins.is_empty(), "and starts with no saved logins");
        let mut seen = std::collections::HashSet::new();
        assert!(back.agents.iter().all(|a| seen.insert(a.id)));
        let said = back.agents[1].messages.iter().any(|m| m.text.contains("new id")) || back.toast.as_ref().is_some_and(|t| t.0.contains(&second));
        assert!(said, "the person is told");
    }

    #[test]
    fn a_leftover_browser_folder_keeps_its_id_from_being_handed_out() {
        let app = App::demo();
        let top = app.agents.iter().map(|a| a.id).max().unwrap();
        let left = top + 40;
        std::fs::create_dir_all(crate::engines::browser::home(left).join("profile")).unwrap();
        let json = crate::persist::snapshot_json(&app);
        let mut back = App::demo();
        crate::persist::apply_json(&mut back, &json);
        let before: Vec<u64> = back.agents.iter().map(|a| a.id).collect();
        back.duplicate_agent(0);
        let new = back.agents.iter().map(|a| a.id).find(|id| !before.contains(id)).unwrap();
        let _ = std::fs::remove_dir_all(crate::engines::browser::home(left));
        assert!(new > left, "the copy got {new}, at or below a leftover profile ({left})");
    }

    #[test]
    fn editing_keeps_permission_unless_changed() {
        let mut app = App::demo();
        app.agents[0].permission = Permission::Workspace;
        crate::creator::edit_agent(&mut app, 0);
        assert!(app.draft.permission == Permission::Workspace);
        app.draft.name = "Renamed".into();
        crate::creator::finish_for_test(&mut app);
        assert_eq!(app.agents[0].name, "Renamed");
        assert!(app.agents[0].permission == Permission::Workspace);
    }

    #[test]
    fn mute_and_unread_toggle() {
        let mut app = App::demo();
        let was = app.agents[0].notify;
        app.toggle_mute(0);
        assert_eq!(app.agents[0].notify, !was);
        app.agents[0].unread = 0;
        app.toggle_unread(0);
        assert_eq!(app.agents[0].unread, 1);
        app.toggle_unread(0);
        assert_eq!(app.agents[0].unread, 0);
    }

    #[test]
    fn appearance_and_settings_page_survive_a_restart() {
        let mut app = App::demo();
        app.appearance = crate::theme::Appearance::Light;
        app.settings_section = 3;
        app.accent = 2;
        app.zoom = 1.15;
        app.send_with_cmd = true;
        app.moving_faces = false;
        app.seasons = false;
        app.notices.rooms = false;
        app.notices.only_away = false;
        let json = crate::persist::snapshot_json(&app);
        let mut b = App::demo();
        crate::persist::apply_json(&mut b, &json);
        assert_eq!(b.appearance, crate::theme::Appearance::Light);
        assert_eq!(b.settings_section, 3);
        assert_eq!((b.accent, b.zoom, b.send_with_cmd, b.moving_faces), (2, 1.15, true, false));
        assert_eq!(b.notices, app.notices);
        assert!(!b.seasons, "the Seasons switch is kept");
    }
}

/// The safety check of a skill, shown before it's added or on demand.
#[derive(Clone, Debug)]
pub struct ScanReview {
    pub title: String,
    pub report: crate::skillscan::Report,
    /// The folder being added, or None for a check of one already here.
    pub adding: Option<std::path::PathBuf>,
}
