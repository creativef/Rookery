// Rookery — saving and loading the workspace between runs.
//
// Everything is written to a single JSON file under the user's Application
// Support folder. Attachment paths are never written, so the file does not
// record where a picked file came from. The transient fields (toasts, timers,
// the detected-server list) are left at their defaults on load.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::model::{
    App, Agent, Attachment, Browser, Channel, Draft, LibraryItem, QueueState, Routine,
    SessionState, Tab_,
};

/// The part of `App` that is written to disk.
#[derive(Serialize, Deserialize)]
pub struct Persist {
    pub agents: Vec<Agent>,
    pub channels: Vec<Channel>,
    pub browser: Browser,
    #[serde(default)]
    pub routines: Vec<Routine>,
    #[serde(default)]
    pub library: Vec<LibraryItem>,
    /// Workflows. Older saves had a demo `workflows` field; it is ignored.
    #[serde(default)]
    pub flows: Vec<crate::flow::Flow>,
    #[serde(default)]
    pub flow_sel: usize,
    pub tab: Tab_,
    pub selected: usize,
    pub selected_channel: usize,
    pub search: String,
    pub channel_composer: String,
    pub pending: Vec<Attachment>,
    pub draft: Draft,
    pub show_archived: bool,
    pub right_tab: usize,
    /// Messages between agents still waiting for an answer.
    #[serde(default)]
    pub mail_jobs: std::collections::HashMap<u64, crate::mail::Mail>,
    /// Messages to several agents still collecting answers.
    #[serde(default)]
    pub mail_groups: std::collections::HashMap<u64, crate::mail::MailGroup>,
    /// Agents woken by a board comment, still answering.
    #[serde(default)]
    pub comment_jobs: std::collections::HashMap<u64, crate::talk::CommentJob>,
    /// Room turns still owed an answer: queue item -> (room, agent).
    #[serde(default)]
    pub room_jobs: std::collections::HashMap<u64, (u64, u64)>,
    #[serde(default)]
    pub projects: crate::projects::Store,
    /// Night shifts (the newest 20).
    #[serde(default)]
    pub shifts: Vec<crate::nightshift::Shift>,
    #[serde(default)]
    pub job_models: std::collections::HashMap<u64, String>,
    #[serde(default)]
    pub job_budgets: std::collections::HashMap<u64, f64>,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub reviews: Vec<crate::secondop::Review>,
    /// What agents learned from the person.
    #[serde(default)]
    pub learn: crate::lessons::Store,
    pub app_name: String,
    pub seed_counter: u64,
    #[serde(default)]
    pub agent_ids_used: u64,
    #[serde(default)]
    pub onboarded: bool,
    #[serde(default)]
    pub calm: bool,
    #[serde(default = "yes")]
    pub moving_faces: bool,
    #[serde(default = "yes")]
    pub seasons: bool,
    #[serde(default)]
    pub notices: crate::notify::Prefs,
    #[serde(default)]
    pub stuck: crate::stuck::Prefs,
    #[serde(default)]
    pub voice: crate::voice::Store,
    #[serde(default)]
    pub send_with_cmd: bool,
    /// Review agents' memory every N turns (0: off).
    #[serde(default = "review_every")]
    pub review_every: u32,
    #[serde(default = "snapshot_keep")]
    pub snapshot_keep: usize,
    /// Changes open beside an agent's chat: agent -> run.
    #[serde(default)]
    pub work_open: std::collections::HashMap<u64, u64>,
    /// The chat's share of the window beside work, once dragged.
    #[serde(default)]
    pub chat_share: Option<f32>,
    #[serde(default)]
    pub job_costs: Vec<crate::spend::JobCost>,
    #[serde(default)]
    pub bg_routines: bool,
    #[serde(default)]
    pub connectors: Vec<crate::connectors::Connector>,
    #[serde(default)]
    pub pages: Vec<crate::pages::Page>,
    #[serde(default)]
    pub hook_port: u16,
    #[serde(default)]
    pub about_me: String,
    #[serde(default)]
    pub project_facts: String,
    /// All agents together, dollars a day.
    #[serde(default)]
    pub overall_usd: Option<f64>,
    #[serde(default)]
    pub custom_providers: Vec<crate::catalog::CustomProvider>,
    #[serde(default = "one")]
    pub zoom: f32,
    #[serde(default = "hundred")]
    pub text_size: u32,
    /// Which type scale the sizes above were chosen under. 0 = before Inter
    /// and the larger sizes (2026-12-13); those saves start over at 100%.
    #[serde(default)]
    pub type_scale: u32,
    /// Which save format wrote this: 0 before the house (2026-12-23).
    #[serde(default)]
    pub format: u32,
    #[serde(default = "yes")]
    pub board_open: bool,
    #[serde(default)]
    pub spend: Vec<crate::spend::Row>,
    #[serde(default)]
    pub spend_since: Option<i64>,
    #[serde(default)]
    pub plan_fees: std::collections::BTreeMap<String, f64>,
    #[serde(default)]
    pub export: crate::export::Prefs,
    #[serde(default)]
    pub palette: crate::theme::Palette,
    #[serde(default)]
    pub accent: usize,
    /// Which look the settings were saved under (2 and up: after the first
    /// redesign). Older saves had an accent from the old look, reset once.
    #[serde(default)]
    pub look: u32,
    #[serde(default)]
    pub compact: bool,
    #[serde(default)]
    pub show_placeholders: bool,
    /// What an older Rookery can read: "By the clock" is saved here as
    /// Match the Mac, so going back to an older version never fails on it.
    #[serde(default)]
    pub appearance: crate::theme::Appearance,
    /// The house's own choice (it may be "By the clock"); wins when present.
    #[serde(default)]
    pub house_appearance: Option<crate::theme::Appearance>,
    #[serde(default)]
    pub settings_section: usize,
    /// Which providers have a key in the Keychain. The keys themselves are
    /// never written here.
    #[serde(default)]
    pub keys_saved: Vec<crate::engines::keys::KeyProvider>,
}

impl Persist {
    pub(crate) fn from_app(app: &App) -> Persist {
        Persist {
            agents: app.agents.clone(),
            channels: app.channels.clone(),
            browser: app.browser.clone(),
            routines: app.routines.clone(),
            library: app.library.clone(),
            flows: app.flows.clone(),
            flow_sel: app.flow_sel,
            tab: app.tab,
            selected: app.selected,
            selected_channel: app.selected_channel,
            search: app.search.clone(),
            channel_composer: app.channel_composer.clone(),
            pending: app.pending.clone(),
            draft: app.draft.clone(),
            show_archived: app.show_archived,
            right_tab: app.right_tab,
            mail_jobs: app.mail_jobs.clone(),
            mail_groups: app.mail_groups.clone(),
            comment_jobs: app.comment_jobs.clone(),
            room_jobs: app.room_jobs.clone(),
            projects: app.projects.clone(),
            shifts: app.shifts.iter().rev().take(20).rev().cloned().collect(),
            job_models: app.job_models.clone(),
            job_budgets: app.job_budgets.clone(),
            notes: app.notes.clone(),
            reviews: app.reviews.iter().rev().take(100).rev().cloned().collect(),
            learn: app.learn.clone(),
            app_name: app.app_name.clone(),
            seed_counter: app.seed_counter,
            agent_ids_used: app.agent_ids_used,
            onboarded: app.onboarded,
            calm: app.calm,
            moving_faces: app.moving_faces,
            seasons: app.seasons,
            notices: app.notices.clone(),
            stuck: app.stuck.clone(),
            voice: app.voice.clone(),
            send_with_cmd: app.send_with_cmd,
            review_every: app.review_every,
            snapshot_keep: app.snapshot_keep,
            work_open: app.house.side.saved().into_iter().filter(|(id, _)| app.agents.iter().any(|a| a.id == *id)).collect(),
            chat_share: app.house.side.share,
            job_costs: app.job_costs.clone(),
            bg_routines: app.bg_routines,
            connectors: app.connectors.clone(),
            pages: app.pages.clone(),
            hook_port: app.hook_port,
            about_me: app.about_me.clone(),
            project_facts: app.project_facts.clone(),
            overall_usd: app.overall_usd,
            custom_providers: app.custom_providers.clone(),
            zoom: app.zoom,
            text_size: app.text_size,
            type_scale: TYPE_SCALE,
            format: FORMAT,
            board_open: app.board_open,
            spend: app.spend.clone(),
            spend_since: app.spend_since,
            plan_fees: app.plan_fees.clone(),
            export: app.export.clone(),
            palette: app.palette,
            accent: app.accent,
            look: 2,
            compact: app.compact,
            show_placeholders: app.show_placeholders,
            appearance: if app.appearance == crate::theme::Appearance::Clock { crate::theme::Appearance::System } else { app.appearance },
            house_appearance: Some(app.appearance),
            settings_section: app.settings_section,
            keys_saved: app.keys_saved.clone(),
        }
    }

    pub(crate) fn apply(self, app: &mut App) {
        app.agents = self.agents;
        // Older saves had no pinned facts: pin the newest while they fit.
        for a in &mut app.agents {
            if a.memory_v < 2 {
                crate::memory::settle_old_pins(&mut a.memories);
                a.memory_v = 2;
            }
        }
        app.channels = self.channels;
        app.browser = self.browser;
        app.routines = self.routines;
        // Room answers in flight don't survive a restart.
        for c in &mut app.channels {
            c.author_queue = 0;
        }
        app.upgrade_routines();
        app.library = self.library;
        app.flows = self.flows;
        app.flow_sel = self.flow_sel.min(app.flows.len().saturating_sub(1));
        app.settle_flows_after_restart();
        app.settle_browser_after_restart();
        // every launch opens on Home with the whole house, whatever page was
        // open at quit (the saved tab is kept in the file, but not used)
        let _ = self.tab;
        app.tab = crate::model::Tab_::Agents;
        app.house.in_agent = false;
        app.house.about = false;
        app.house.room_list = true;
        app.house.side = crate::workside::WorkSide { open: self.work_open.clone(), share: self.chat_share.filter(|s| s.is_finite()), ..Default::default() };
        app.selected = self.selected.min(app.agents.len().saturating_sub(1));
        app.selected_channel = self
            .selected_channel
            .min(app.channels.len().saturating_sub(1));
        app.search = self.search;
        app.channel_composer = self.channel_composer;
        app.pending = self.pending;
        app.draft = self.draft;
        app.show_archived = self.show_archived;
        app.right_tab = self.right_tab.min(4);
        app.app_name = self.app_name;
        app.seed_counter = self.seed_counter;
        app.agent_ids_used = self.agent_ids_used;
        app.onboarded = self.onboarded;
        app.calm = self.calm;
        app.moving_faces = self.moving_faces;
        app.seasons = self.seasons;
        app.notices = self.notices.clone();
        app.stuck = self.stuck.clone();
        app.voice = self.voice.clone();
        app.send_with_cmd = self.send_with_cmd;
        app.job_costs = self.job_costs.clone();
        app.bg_routines = self.bg_routines;
        app.connectors = self.connectors.clone();
        app.pages = self.pages.clone();
        app.hook_port = self.hook_port;
        app.about_me = self.about_me.clone();
        app.project_facts = self.project_facts.clone();
        app.snapshot_keep = if crate::changes::KEEP_CHOICES.contains(&self.snapshot_keep) { self.snapshot_keep } else { crate::changes::KEEP_DEFAULT };
        app.review_every = if crate::memory::REVIEW_CHOICES.contains(&self.review_every) { self.review_every } else { crate::memory::REVIEW_DEFAULT };
        app.overall_usd = self.overall_usd.filter(|v| v.is_finite() && *v >= 0.0);
        app.custom_providers = self.custom_providers.clone();
        app.zoom = self.zoom.clamp(crate::sizes::ZOOM_MIN, crate::sizes::ZOOM_MAX);
        app.text_size = self.text_size.clamp(crate::sizes::TEXT_MIN, crate::sizes::TEXT_MAX);
        if self.type_scale < TYPE_SCALE {
            // Sizes picked to make up for the old small text would be too big now.
            app.zoom = 1.0;
            app.text_size = 100;
        }
        app.palette = self.palette;
        app.board_open = self.board_open;
        app.spend = self.spend.clone();
        app.spend_since = self.spend_since;
        app.plan_fees = self.plan_fees.clone();
        app.export = self.export.clone();
        // kept as saved: the house has one accent, but an older Rookery reads this
        app.accent = if self.look < 2 { 0 } else { self.accent.min(4) };
        app.compact = self.compact;
        app.show_placeholders = self.show_placeholders;
        app.appearance = self.house_appearance.unwrap_or(self.appearance);
        app.settings_section = self.settings_section;
        app.keys_saved = self.keys_saved;

        app.shifts = self.shifts.clone();
        app.job_models = self.job_models.clone();
        app.job_budgets = self.job_budgets.clone();
        app.notes = self.notes.clone();
        app.reviews = self.reviews.clone();
        app.learn = self.learn.clone();
        for r in &app.reviews {
            for (qid, agent) in [(r.job, r.reviewer), (r.fix_job, r.author)] {
                if let Some(qid) = qid.filter(|q| app.job_alive(agent, *q)) {
                    app.flow_jobs.insert(qid, crate::flow::JobOut::default());
                }
            }
        }
        app.projects = self.projects.clone();
        app.projects_restored();
        // a shift's jobs are still owed their answers
        for s in &app.shifts {
            let jobs: Vec<(u64, u64)> = s.tasks.iter().filter(|t| t.state == crate::nightshift::TaskState::Running).filter_map(|t| t.job.map(|q| (q, t.owner))).chain(s.plan_job.map(|q| (q, s.lead))).collect();
            for (qid, agent) in jobs {
                if app.job_alive(agent, qid) {
                    app.flow_jobs.insert(qid, crate::flow::JobOut::default());
                }
            }
        }
        // A room's turn that was answering when Rookery closed is still owed:
        // keep it, so the room waits for it instead of giving up.
        for (qid, (cid, agent)) in self.room_jobs {
            if app.job_alive(agent, qid) {
                app.flow_jobs.insert(qid, crate::flow::JobOut::default());
                app.room_jobs.insert(qid, (cid, agent));
            }
        }

        // A real engine run can't survive a restart. Its job goes back in the
        // queue and runs again once by itself, in the same conversation, told
        // to pick up where it left off. Closed again mid-run, it waits for
        // the person to press Resume.
        let mut picked_up: Vec<(usize, u64)> = Vec::new();
        for (ai, a) in app.agents.iter_mut().enumerate() {
            // OpenRouter listed batch-only variants (`...:batch`) for a while
            // and its chat endpoint refuses them: keep the chat version
            if let Some(m) = a.model.trim().strip_suffix(":batch") {
                a.model = m.to_string();
            }
            if !a.provider.is_real() {
                continue;
            }
            let mut interrupted = false;
            let mut again: Option<u64> = None;
            for q in &mut a.queue {
                if q.state == QueueState::Running {
                    q.state = QueueState::Waiting;
                    q.started = 0;
                    interrupted = true;
                    if q.resumed == 0 && !a.queue_paused {
                        q.resumed = 1;
                        again = Some(q.id);
                    }
                }
            }
            match again {
                Some(qid) => {
                    let p = a.prompts.get(&qid).cloned().unwrap_or_else(|| a.queue.iter().find(|q| q.id == qid).map(|q| q.text.clone()).unwrap_or_default());
                    a.prompts.insert(qid, format!("{PICK_UP}\n\n{p}"));
                    a.session = SessionState::Working;
                    picked_up.push((ai, qid));
                }
                None if interrupted || a.session == SessionState::Working => a.session = SessionState::Paused,
                None => {}
            }
        }
        for (ai, qid) in picked_up {
            let note = "Rookery was closed while this was running, so it picks the job up again where it left off.".to_string();
            if let Some(p) = app.projects.of_job(qid).and_then(|id| app.projects.get_mut(id)) {
                p.log("Rookery was closed in the middle of a step. Nothing is lost: it picks that step up again.");
                continue;
            }
            match app.room_jobs.get(&qid).and_then(|(cid, _)| app.channels.iter().position(|c| c.id == *cid)) {
                Some(ci) => {
                    let who = app.agents[ai].name.clone();
                    app.room_note(ci, format!("{who}: {note}"));
                }
                None => {
                    app.push_engine_message(ai, crate::model::Speaker::System, crate::model::MsgKind::Note, note);
                }
            }
        }

        crate::mail::restore(app, self.mail_jobs, self.mail_groups);
        crate::talk::restore(app, self.comment_jobs);

        // Transient state stays at its defaults.
        app.toast = None;
        app.show_diag = false;
        app.show_names = false;
        app.tick = 0;
        app.acc = 0.0;
        app.settle_agent_ids();
    }
}

/// Put in front of a job Rookery picks up again after being closed mid-run.
pub const PICK_UP: &str = "(Rookery was closed while you were working on this. Pick up where you left off: check what is already done before doing it again.)";

/// Where the state file lives. On macOS this is
/// `~/Library/Application Support/openbot/state.json`.
pub fn state_path() -> std::path::PathBuf {
    data_dir().join("state.json")
}

/// Rookery's own folder: `~/Library/Application Support/Rookery`, or the
/// old shared `openbot` folder until its files are copied over (moving.rs).
/// Everything Rookery keeps goes here.
pub fn data_dir() -> std::path::PathBuf {
    crate::moving::data_dir()
}

/// Write the workspace to disk. Returns the reason when it cannot.
pub fn save(app: &App) -> Result<(), String> {
    save_to(app, &state_path())
}

fn save_to(app: &App, path: &std::path::Path) -> Result<(), String> {
    Pending::take(app, path).write()
}

/// Every save is numbered when it's taken; a save never lands over a newer
/// one, and an unchanged workspace isn't written again.
static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static WRITTEN: std::sync::Mutex<Option<HashMap<std::path::PathBuf, (u64, u64)>>> = std::sync::Mutex::new(None);

/// A copy of the workspace, taken on the app's thread, to be written anywhere.
pub struct Pending {
    seq: u64,
    data: Persist,
    path: std::path::PathBuf,
    newer: Vec<crate::lenient::Fallback>,
}

impl Pending {
    pub fn take(app: &App, path: &std::path::Path) -> Pending {
        Pending { seq: SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst), data: Persist::from_app(app), path: path.to_path_buf(), newer: app.newer_values.clone() }
    }

    pub fn write(self) -> Result<(), String> {
        let mut written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
        let written = written.get_or_insert_with(HashMap::new);
        let (last_seq, last_hash) = written.get(&self.path).copied().unwrap_or((0, 0));
        if self.seq <= last_seq {
            return Ok(()); // a newer save is already there
        }
        let data = if self.newer.is_empty() {
            serde_json::to_string(&self.data).map_err(|e| e.to_string())?
        } else {
            // what a newer Rookery saved goes back where it was
            let mut v = serde_json::to_value(&self.data).map_err(|e| e.to_string())?;
            crate::lenient::restore(&mut v, &self.newer);
            serde_json::to_string(&v).map_err(|e| e.to_string())?
        };
        let hash = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            data.hash(&mut h);
            h.finish()
        };
        if hash == last_hash && self.path.is_file() {
            written.insert(self.path, (self.seq, hash));
            return Ok(());
        }
        let path = self.path.clone();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            // the first save of a day keeps yesterday's file as a backup
            if path == state_path() && !crate::demo_only() {
                crate::backup::daily(dir);
            }
        }
        // Write a new file, then swap it in, so a crash mid-save leaves the old
        // file whole instead of half a file.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        written.insert(self.path, (self.seq, hash));
        Ok(())
    }
}

enum Job {
    Save(Pending),
    Flush(std::sync::mpsc::Sender<()>),
}

/// The autosave: copies the workspace when something may have changed (the
/// person did something, or an agent is at work), or once a minute anyway,
/// and writes it on its own thread, so the window never waits on the disk.
#[derive(Default)]
pub struct Autosave {
    since: f32,
    busy: bool,
    tx: Option<std::sync::mpsc::Sender<Job>>,
    last: Option<std::time::Instant>,
}

pub const AUTOSAVE_EVERY: f32 = 5.0;
pub const AUTOSAVE_ANYWAY: f32 = 60.0;

impl Autosave {
    /// Called every frame. `activity`: input, or work under way, this frame.
    /// True when it took a copy to save.
    pub fn maybe(&mut self, app: &App, path: &std::path::Path, activity: bool, dt: f32) -> bool {
        self.since += dt;
        self.busy |= activity;
        if !(self.since >= AUTOSAVE_EVERY && self.busy || self.since >= AUTOSAVE_ANYWAY) {
            return false;
        }
        self.since = 0.0;
        self.busy = false;
        let p = Pending::take(app, path);
        let tx = self.tx.get_or_insert_with(|| {
            let (tx, rx) = std::sync::mpsc::channel::<Job>();
            std::thread::spawn(move || {
                for job in rx {
                    match job {
                        Job::Save(p) => {
                            if let Err(e) = p.write() {
                                eprintln!("could not save state: {e}");
                            }
                        }
                        Job::Flush(done) => {
                            let _ = done.send(());
                        }
                    }
                }
            });
            tx
        });
        let _ = tx.send(Job::Save(p));
        true
    }

    /// The window's call, every frame: time by the clock (frames are rare
    /// while nothing moves).
    pub fn tick(&mut self, app: &App, path: &std::path::Path, activity: bool) -> bool {
        let now = std::time::Instant::now();
        let dt = self.last.map(|t| (now - t).as_secs_f32()).unwrap_or(0.0);
        self.last = Some(now);
        self.maybe(app, path, activity, dt)
    }

    /// Wait until every copy handed over is written.
    pub fn flush(&mut self) {
        if let Some(tx) = &self.tx {
            let (done, wait) = std::sync::mpsc::channel();
            if tx.send(Job::Flush(done)).is_ok() {
                let _ = wait.recv_timeout(std::time::Duration::from_secs(30));
            }
        }
    }
}

/// Load the workspace from disk. Silently keeps the seeded state when the
/// file is missing or cannot be read.
pub fn load(app: &mut App) {
    load_from(app, &state_path())
}

/// Read the saved workspace without changing any file (no migration copies,
/// no renames): for `rookery doctor`, which only looks.
pub fn load_read_only(app: &mut App) {
    if let Some(p) = std::fs::read_to_string(state_path()).ok().and_then(|d| serde_json::from_str::<Persist>(&d).ok()) {
        p.apply(app);
    }
}

pub(crate) fn load_from(app: &mut App, path: &std::path::Path) {
    let path = path.to_path_buf();
    let Ok(data) = std::fs::read_to_string(&path) else {
        return;
    };
    let read = crate::lenient::read::<Persist>(&data);
    let Ok((persist, newer)) = read else {
        // Keep a file we can't read instead of overwriting it on the next save.
        // dated, so a second broken file never replaces the first
        let mut kept = path.with_extension(format!("broken-{}.json", crate::backup::stamp()));
        let mut n = 1;
        while kept.exists() {
            n += 1;
            kept = path.with_extension(format!("broken-{}-{n}.json", crate::backup::stamp()));
        }
        let _ = std::fs::rename(&path, kept);
        return;
    };
    // a save from an older Rookery changes shape when loaded: back it up first
    let migrating = persist.type_scale < TYPE_SCALE;
    let from_before_the_house = persist.format < FORMAT;
    // Another version's file (older or newer) is copied aside before this
    // one first saves over it. Pictures and the sample workspace never save.
    if (persist.format != FORMAT || !newer.is_empty()) && !crate::demo_only() {
        if let Some(dir) = path.parent() {
            crate::backup::now(dir, if persist.format > FORMAT || !newer.is_empty() { "before-older-version-saves" } else { "before-format-change" });
        }
    }
    persist.apply(app);
    if !newer.is_empty() {
        app.note_for_you(format!(
            "A newer Rookery saved this workspace. {} it didn't know {} its usual default here, and {} kept for the newer version. A copy of the file is in Backups.",
            if newer.len() == 1 { "One setting".to_string() } else { format!("{} settings", newer.len()) },
            if newer.len() == 1 { "uses" } else { "use" },
            if newer.len() == 1 { "is" } else { "are" },
        ));
    }
    app.newer_values = newer;
    // The first open of the house: colour accents and "Your own theme" are
    // retired. Say so once; the old choice stays saved, untouched.
    if from_before_the_house && (app.appearance == crate::theme::Appearance::Custom || app.accent != 0) {
        app.note_for_you(retired_note(app.appearance == crate::theme::Appearance::Custom));
    }
    if (migrating || app.agents.iter().any(|a| !a.provider.is_real()) || app.room_talk_in_chats() > 0) && !cfg!(test) && !crate::demo_only() {
        if let Some(dir) = path.parent() {
            crate::backup::now(dir, "before-migration");
        }
    }
    // Older saves still hold the demo agents. Keep a copy, then take them out.
    if app.agents.iter().any(|a| !a.provider.is_real()) {
        let _ = std::fs::copy(&path, path.with_extension("before-cleanup.json"));
        let n = app.remove_stand_ins();
        app.say(format!("Removed {n} demo agents. A copy of the old workspace is kept beside it."));
    }
    // Room talk used to be copied into each agent's own chat. It lives in the
    // room; take the copies out (a backup of the file is kept first).
    if app.room_talk_in_chats() > 0 {
        let _ = std::fs::copy(&path, path.with_extension("before-room-split.json"));
        app.split_room_talk();
    }
}

/// The saved form of the app, as JSON (tests, and the message count).
pub fn snapshot_json(app: &App) -> String {
    serde_json::to_string(&Persist::from_app(app)).unwrap_or_default()
}

/// Load the saved form from JSON into an app (used by tests).
#[cfg(test)]
pub fn apply_json(app: &mut App, json: &str) {
    if let Ok(p) = serde_json::from_str::<Persist>(json) {
        p.apply(app);
    }
}

#[cfg(test)]
mod newer_tests {
    use super::*;
    #[test]
    fn the_first_open_of_the_house_says_once_that_accents_and_own_themes_are_retired() {
        let dir = std::env::temp_dir().join(format!("rookery-retired-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        let mut demo = App::demo();
        for a in &mut demo.agents {
            a.provider = crate::providers::Provider::Claude;
        }
        demo.accent = 3;
        let mut v = serde_json::to_value(Persist::from_app(&demo)).unwrap();
        v.as_object_mut().unwrap().remove("format");
        std::fs::write(&path, serde_json::to_string(&v).unwrap()).unwrap();
        let mut app = App::new();
        load_from(&mut app, &path);
        assert!(app.notes.iter().any(|n| n.contains("new look")), "{:?}", app.notes);
        assert_eq!(app.accent, 3, "the old choice stays saved");
        // read and closed, then saved by the house: it isn't said again
        app.notes.clear();
        save_to(&app, &path).unwrap();
        let mut again = App::new();
        load_from(&mut again, &path);
        assert!(!again.notes.iter().any(|n| n.contains("new look")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_workspace_with_a_value_from_a_newer_rookery_loads_whole_and_keeps_that_value() {
        let dir = std::env::temp_dir().join(format!("rookery-newer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        let mut demo = App::demo();
        for a in &mut demo.agents {
            a.provider = crate::providers::Provider::Claude; // real agents, kept on load
        }
        let mut v = serde_json::to_value(Persist::from_app(&demo)).unwrap();
        v["appearance"] = serde_json::Value::String("Twilight".into());
        std::fs::write(&path, serde_json::to_string(&v).unwrap()).unwrap();

        let mut app = App::new();
        load_from(&mut app, &path);
        assert_eq!(app.agents.len(), demo.agents.len(), "every agent loads");
        assert_eq!(app.channels.len(), demo.channels.len());
        assert!(std::fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains("broken")), "not set aside as damaged");
        assert_eq!(app.appearance, crate::theme::Appearance::System);
        assert!(app.notes.iter().any(|n| n.contains("newer Rookery")), "{:?}", app.notes);
        // a copy was kept before this version saves over it
        let backups: Vec<String> = std::fs::read_dir(crate::backup::dir(&dir)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(backups.iter().any(|b| b.contains("before-older-version-saves")), "{backups:?}");
        // saved again, the newer value is still there for the newer Rookery
        save_to(&app, &path).unwrap();
        let back: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back["appearance"], "Twilight");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn by_the_clock_saves_a_value_an_older_rookery_can_read_and_comes_back_as_by_the_clock() {
        let dir = std::env::temp_dir().join(format!("rookery-clock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        let mut app = App::demo();
        for a in &mut app.agents {
            a.provider = crate::providers::Provider::Claude;
        }
        app.appearance = crate::theme::Appearance::Clock;
        save_to(&app, &path).unwrap();
        let back: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        // the field the older app reads holds one of its own four values
        assert!(["System", "Light", "Dark", "Custom"].contains(&back["appearance"].as_str().unwrap()), "{}", back["appearance"]);
        let mut again = App::new();
        load_from(&mut again, &path);
        assert_eq!(again.appearance, crate::theme::Appearance::Clock);
        // a file saved by the first house build ("Clock" in the old field) loads too
        let mut v = back.clone();
        v["appearance"] = serde_json::json!("Clock");
        v.as_object_mut().unwrap().remove("house_appearance");
        std::fs::write(&path, serde_json::to_string(&v).unwrap()).unwrap();
        let mut first = App::new();
        load_from(&mut first, &path);
        assert_eq!(first.appearance, crate::theme::Appearance::Clock);
        assert_eq!(first.agents.len(), app.agents.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_copy_made_before_a_version_change_outlives_the_daily_rotation() {
        let dir = std::env::temp_dir().join(format!("rookery-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let b = crate::backup::dir(&dir);
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join("state-2026-01-01-000000-before-format-change.json"), "{}").unwrap();
        for d in 1..=40 {
            std::fs::write(b.join(format!("state-2026-02-{d:02}-000000-daily.json")), "{}").unwrap();
        }
        crate::backup::prune(&dir, crate::backup::KEEP);
        let left: Vec<String> = std::fs::read_dir(&b).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(left.iter().any(|n| n.contains("before-format-change")), "{left:?}");
        assert_eq!(left.len(), crate::backup::KEEP + 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_from_before_the_house_is_backed_up_before_the_first_save() {
        let dir = std::env::temp_dir().join(format!("rookery-oldfmt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        let mut v = serde_json::to_value(Persist::from_app(&App::demo())).unwrap();
        v.as_object_mut().unwrap().remove("format");
        std::fs::write(&path, serde_json::to_string(&v).unwrap()).unwrap();
        let mut app = App::new();
        load_from(&mut app, &path);
        let backups: Vec<String> = std::fs::read_dir(crate::backup::dir(&dir)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(backups.iter().any(|b| b.contains("before-format-change")), "{backups:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A big workspace: 30 agents with 2,000 messages each, 6 rooms with 5,000.
    pub(crate) fn big_app() -> App {
        let mut app = App::demo();
        let text = "A reply of ordinary length, about two lines of chat, with a file path ~/work/notes.md and a number 42. ".repeat(3);
        while app.agents.len() < 30 {
            let mut a = app.agents[0].clone();
            a.id = 10_000 + app.agents.len() as u64;
            app.agents.push(a);
        }
        for a in &mut app.agents {
            a.messages = (0..2000).map(|k| crate::model::Message { id: k, speaker: crate::model::Speaker::Agent, who: String::new(), text: text.clone(), kind: crate::model::MsgKind::Text, time: "12:00".into(), delivered: true, attachments: Vec::new() }).collect();
        }
        for c in &mut app.channels {
            let m = c.messages.first().cloned();
            if let Some(m) = m {
                c.messages = (0..5000).map(|k| { let mut x = m.clone(); x.id = k; x.text = text.clone(); x }).collect();
            }
        }
        app
    }

    #[test]
    fn an_unchanged_workspace_is_not_written_again_and_an_old_save_never_wins() {
        let dir = std::env::temp_dir().join(format!("rookery-autosave-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("state.json");
        let mut app = App::demo();
        save_to(&app, &path).unwrap();
        let written = |p: &std::path::Path| std::fs::metadata(p).unwrap().modified().unwrap();
        let first = written(&path);
        std::thread::sleep(std::time::Duration::from_millis(20));
        save_to(&app, &path).unwrap();
        assert_eq!(written(&path), first, "nothing changed: no write");
        // the autosave: quiet (no input, nothing running) means no copy at all
        let mut saver = Autosave::default();
        assert!(!saver.maybe(&app, &path, false, 5.0), "quiet: nothing to do");
        app.agents[0].name = "Renamed".into();
        assert!(saver.maybe(&app, &path, true, 5.0), "after input it saves");
        saver.flush();
        assert!(std::fs::read_to_string(&path).unwrap().contains("Renamed"));
        // a quiet minute still saves, so a change from a timer is never lost
        app.agents[0].name = "Timer".into();
        assert!(!saver.maybe(&app, &path, false, 30.0));
        assert!(saver.maybe(&app, &path, false, 31.0));
        saver.flush();
        assert!(std::fs::read_to_string(&path).unwrap().contains("Timer"));
        // a save taken earlier never lands over a newer one
        let old = Pending::take(&app, &path);
        app.agents[0].name = "Newest".into();
        save_to(&app, &path).unwrap();
        old.write().unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("Newest"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn measure_saving_a_big_workspace() {
        let app = big_app();
        let t = std::time::Instant::now();
        let p = Persist::from_app(&app);
        let clone = t.elapsed();
        let t = std::time::Instant::now();
        let pretty = serde_json::to_string_pretty(&p).unwrap();
        let pretty_t = t.elapsed();
        let t = std::time::Instant::now();
        let compact = serde_json::to_string(&p).unwrap();
        let compact_t = t.elapsed();
        let t = std::time::Instant::now();
        let dir = std::env::temp_dir().join(format!("rookery-big-{}", std::process::id()));
        let path = dir.join("state.json");
        save_to(&app, &path).unwrap();
        let first = t.elapsed();
        let t = std::time::Instant::now();
        save_to(&app, &path).unwrap();
        let again = t.elapsed();
        let t = std::time::Instant::now();
        let mut saver = Autosave::default();
        saver.maybe(&app, &path, true, 5.0);
        let ui = t.elapsed();
        saver.flush();
        let _ = std::fs::remove_dir_all(&dir);
        println!("clone {clone:?}; pretty {pretty_t:?} ({} KB); compact {compact_t:?} ({} KB); save {first:?}; save unchanged {again:?}; autosave on the app's thread {ui:?}", pretty.len() / 1024, compact.len() / 1024);
    }
    use crate::model::App;

    #[test]
    fn a_broken_save_is_kept_and_a_save_never_half_writes() {
        let dir = std::env::temp_dir().join(format!("rookery-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        // A save goes to a temp file first and is swapped in whole.
        let mut a = App::demo();
        a.agents[0].name = "Kept".into();
        a.agents[0].provider = crate::providers::Provider::Claude;
        save_to(&a, &path).unwrap();
        assert!(!path.with_extension("json.tmp").exists(), "nothing half-written is left");
        let mut b = App::demo();
        load_from(&mut b, &path);
        assert!(b.agents.iter().any(|x| x.name == "Kept"), "the saved agent comes back");
        // A file Rookery can't read is set aside, never overwritten or dropped.
        // an agent saved with a batch-only model comes back with the chat one
        let mut m = App::demo();
        m.agents[0].model = "deepseek/deepseek-v4.1-flash-1017:batch".into();
        let json = snapshot_json(&m);
        let mut back = App::demo();
        apply_json(&mut back, &json);
        assert_eq!(back.agents[0].model, "deepseek/deepseek-v4.1-flash-1017");
        let broken = "{\"agents\": [ this is not json";
        std::fs::write(&path, broken).unwrap();
        let mut c = App::demo();
        let before = c.agents.len();
        load_from(&mut c, &path);
        assert_eq!(c.agents.len(), before, "the app still opens");
        let kept = || -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("state.broken")).collect();
            v.sort();
            v
        };
        assert_eq!(kept().len(), 1);
        assert_eq!(std::fs::read_to_string(dir.join(&kept()[0])).unwrap(), broken, "the unreadable file is kept as it was");
        // The next save can't touch the kept copy.
        save_to(&c, &path).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(&kept()[0])).unwrap(), broken);
        // Broken a second time: the first kept copy stays too.
        std::fs::write(&path, "second broken").unwrap();
        load_from(&mut c, &path);
        assert_eq!(kept().len(), 2, "{:?}", kept());
        assert!(kept().iter().any(|k| std::fs::read_to_string(dir.join(k)).unwrap() == broken));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sizes_stick_and_old_small_text_choices_start_over() {
        let mut a = App::demo();
        a.text_size = 115;
        a.zoom = 1.2;
        let p = Persist::from_app(&a);
        let mut b = App::demo();
        serde_json::from_value::<Persist>(serde_json::to_value(&p).unwrap()).unwrap().apply(&mut b);
        assert_eq!((b.text_size, b.zoom), (115, 1.2), "sizes come back after a restart");

        // A save from before the bigger type: its sizes made up for small text.
        let mut v = serde_json::to_value(&p).unwrap();
        v.as_object_mut().unwrap().remove("type_scale");
        let old: Persist = serde_json::from_value(v).unwrap();
        let mut c = App::demo();
        old.apply(&mut c);
        assert_eq!((c.text_size, c.zoom), (100, 1.0));
    }

    #[test]
    fn small_text_is_lifted_and_order_kept() {
        use crate::theme::base_size;
        assert!(base_size(10.5) >= 12.5, "smallest captions are readable");
        assert!(base_size(14.0) >= 15.0);
        let sizes = [9.0, 10.5, 11.0, 11.5, 12.0, 12.5, 13.0, 14.0, 16.0, 20.0, 26.0];
        assert!(sizes.windows(2).all(|w| base_size(w[0]) < base_size(w[1])));
    }

    #[test]
    fn state_round_trips_through_json() {
        let mut a = App::demo();
        // a settled workspace: loading only ever raises this mark
        a.agent_ids_used = 1_000_000;
        let json = serde_json::to_string(&Persist::from_app(&a)).unwrap();
        let back: Persist = serde_json::from_str(&json).unwrap();
        let mut b = App::demo();
        back.apply(&mut b);

        assert_eq!(b.agents.len(), a.agents.len());
        assert_eq!(b.channels.len(), a.channels.len());
        assert_eq!(b.agents[0].name, a.agents[0].name);
        assert_eq!(b.agents[0].messages.len(), a.agents[0].messages.len());
        assert_eq!(b.app_name, a.app_name);
        assert_eq!(b.seed_counter, a.seed_counter);

        // Attachment paths are never serialised.
        assert!(a.pending.iter().all(|f| f.path.is_none()));
        assert!(b.pending.iter().all(|f| f.path.is_none()));

        // Serialising the restored app reproduces the same snapshot.
        assert_eq!(serde_json::to_string(&Persist::from_app(&b)).unwrap(), json);
    }
}


fn yes() -> bool {
    true
}

/// Bumped when the default text sizes change enough that old choices no longer fit.
pub const TYPE_SCALE: u32 = 1;

/// The save format this Rookery writes. A file from another format is
/// backed up before this version first saves over it, so going back to the
/// other Rookery stays safe.
pub const FORMAT: u32 = 2;

/// The one-time note on the first open of the house.
pub fn retired_note(own_theme: bool) -> String {
    format!(
        "Rookery has a new look: the house, in one set of colours that goes from day to evening. {} Choose Day, Evening, By the clock or Match the Mac in Settings > Appearance.",
        if own_theme { "Your own theme and accent colour aren't used any more, but they're still saved, so nothing is lost." } else { "Accent colours aren't used any more; yours is still saved." }
    )
}

fn snapshot_keep() -> usize {
    crate::changes::KEEP_DEFAULT
}

fn review_every() -> u32 {
    crate::memory::REVIEW_DEFAULT
}

fn hundred() -> u32 {
    100
}

fn one() -> f32 {
    1.0
}

#[cfg(test)]
mod outfit_tests {
    use super::*;

    /// An outfit this version doesn't know is drawn as the room's guess and
    /// kept, word for word, when the workspace is saved again; files from
    /// before outfits load with none chosen.
    #[test]
    fn outfits_load_old_files_and_keep_unknown_words() {
        let dir = std::env::temp_dir().join(format!("rookery-outfit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        let mut demo = App::demo();
        for a in &mut demo.agents {
            a.provider = crate::providers::Provider::Claude;
        }
        demo.agents[0].outfit = Some("tiara".into());
        demo.agents[1].outfit = Some("beret".into());
        let mut v = serde_json::to_value(Persist::from_app(&demo)).unwrap();
        // an older file: the third agent has no outfit field at all
        v["agents"][2].as_object_mut().unwrap().remove("outfit");
        std::fs::write(&path, serde_json::to_string(&v).unwrap()).unwrap();
        let mut app = App::new();
        load_from(&mut app, &path);
        let of = |app: &App, id: u64| app.agents.iter().find(|a| a.id == id).and_then(|a| a.outfit.clone());
        let ids: Vec<u64> = demo.agents.iter().map(|a| a.id).collect();
        assert_eq!(app.agents.len(), demo.agents.len(), "{:?}", app.notes);
        assert_eq!(of(&app, ids[0]).as_deref(), Some("tiara"));
        assert_eq!(of(&app, ids[1]).as_deref(), Some("beret"));
        assert_eq!(of(&app, ids[2]), None);
        save_to(&app, &path).unwrap();
        let mut again = App::new();
        load_from(&mut again, &path);
        assert_eq!(of(&again, ids[0]).as_deref(), Some("tiara"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Whatever page was open at quit, the next launch opens on Home with the
    /// whole house; an unsent draft is still there in its chat.
    #[test]
    fn every_launch_opens_on_home_and_keeps_drafts() {
        use crate::model::Tab_;
        let dir = std::env::temp_dir().join(format!("rookery-launch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        for tab in [Tab_::Agents, Tab_::Channels, Tab_::Projects, Tab_::Tasks, Tab_::Library] {
            let mut demo = App::demo();
            for a in &mut demo.agents {
                a.provider = crate::providers::Provider::Claude;
            }
            demo.tab = tab;
            demo.selected = demo.agents.len() - 1;
            demo.house.in_agent = true;
            demo.agents[1].draft = "half a thought".into();
            let id = demo.agents[1].id;
            save_to(&demo, &path).unwrap();
            let mut app = App::new();
            load_from(&mut app, &path);
            assert!(app.tab == Tab_::Agents, "opens on Home");
            assert!(!app.house.in_agent && !app.house.about, "Home, not an agent's page");
            assert_eq!(app.agents.iter().find(|a| a.id == id).map(|a| a.draft.as_str()), Some("half a thought"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Run by hand on a scratch copy of a real workspace: it loads, saves
    /// beside itself and loads again, and prints counts only.
    #[test]
    #[ignore]
    fn scratch_copy_of_a_real_workspace() {
        let Ok(p) = std::env::var("ROOKERY_SCRATCH_STATE") else { return };
        let path = std::path::PathBuf::from(p);
        let mut app = App::new();
        load_from(&mut app, &path);
        let msgs: usize = app.agents.iter().map(|a| a.messages.len()).sum();
        let on_disk = |p: &std::path::Path| crate::backup::message_count(&serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap());
        let out = path.with_file_name("state-resaved.json");
        save_to(&app, &out).unwrap();
        let mut again = App::new();
        load_from(&mut again, &out);
        let msgs2: usize = again.agents.iter().map(|a| a.messages.len()).sum();
        let looks = app.agents.iter().filter(|a| a.outfit.is_some()).count();
        eprintln!("scratch check: agents {} -> {}, messages in agent chats only {} -> {}, rooms {} -> {}, outfits chosen {}", app.agents.len(), again.agents.len(), msgs, msgs2, app.channels.len(), again.channels.len(), looks);
        for (x, y) in app.agents.iter().zip(&again.agents) {
            eprintln!("COUNT agent {} messages {} -> {} queue {} -> {}", x.id, x.messages.len(), y.messages.len(), x.queue.len(), y.queue.len());
        }
        for (x, y) in app.channels.iter().zip(&again.channels) {
            let c = |c: &crate::model::Channel| (c.messages.len(), c.board.len(), c.board.iter().map(|n| n.comments.len()).sum::<usize>(), c.members.len());
            eprintln!("COUNT room {} (messages, notes, comments, members) {:?} -> {:?}", x.id, c(x), c(y));
        }
        eprintln!("COUNT flows {} -> {}, lessons {} -> {}", app.flows.len(), again.flows.len(), app.learn.lessons.len(), again.learn.lessons.len());
        // the same count the app shows: agents' chats and rooms together
        // a job that was running at quit gets one note when it's picked up again
        let notes = |p: &std::path::Path| std::fs::read_to_string(p).unwrap().matches("Rookery was closed while this was running").count();
        let added = notes(&out) - notes(&path);
        eprintln!("COUNT all messages (agents and rooms) {} -> {} ({} of them notes that a running job is picked up again)", on_disk(&path), on_disk(&out), added);
        assert_eq!(on_disk(&path) + added, on_disk(&out), "every message kept, nothing else added");
        assert_eq!(app.agents.len(), again.agents.len());
        assert_eq!(msgs, msgs2);
        // an upgrade keeps everything else too, and the new parts start empty
        let kept = |a: &App| (a.routines.len(), a.flows.iter().map(|f| f.runs.len()).sum::<usize>(), a.pages.len(), a.learn.skills.len(), a.connectors.len(), a.channels.len());
        eprintln!("COUNT (routines, workflow runs, pages, Rookery skills, add-ons, rooms) {:?} -> {:?}", kept(&app), kept(&again));
        assert_eq!(kept(&app), kept(&again));
        assert!(again.teaching.is_none() && again.recorder.is_none(), "no teaching left over");
        assert!(again.learn.skills.iter().all(|s| s.taught.is_none()), "old skills aren't taught ones");
        let _ = std::fs::remove_file(&out);
    }
}
