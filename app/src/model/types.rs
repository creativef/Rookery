//! The app's data: messages, jobs, agents, rooms, the browser, drafts,
//! routines and the library, and the sums for context and compaction.

use std::collections::BTreeMap;

use crate::providers::Provider;
use serde::{Deserialize, Serialize};

use super::*;

// ---------------------------------------------------------------- messages

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Speaker {
    Me,
    Agent,
    System,
    Peer,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MsgKind {
    Text,
    Note,
    File,
    Image,
    Reaction,
    Compacted,
    /// A tool the agent ran (a shell command, a query), shown as a card.
    ToolCall,
    /// The agent is waiting for the person to allow or deny an action.
    Approval,
    /// The agent asked a question with a few fixed options.
    Question,
    /// A fenced code sample, shown in a monospace block.
    Code,
    /// One agent's message to others (or their answers), as a compact row:
    /// `who` says who asked whom, `text` holds the message, the files ride along.
    Relay,
    /// What a run changed in the agent's folder: `text` is "agent:run";
    /// the card and Undo are in changes_ui.rs.
    Changes,
    /// The background review changed the agent's memory; the details and
    /// Undo are in its MsgPart::Memory.
    Memory,
    /// The agent's browser needs the person: a sign-in, or a new site at
    /// "Ask first". The buttons are in its MsgPart::BrowserAsk.
    BrowserAsk,
    /// The agent reached its daily spending limit. The buttons are in its
    /// MsgPart::Limit.
    Limit,
    /// A job was paused because it was going nowhere: Continue, a hint, or
    /// Stop are in its MsgPart::Stuck.
    Stuck,
    /// A lesson learned from the person's feedback; its Undo is in
    /// App.learn.rows.
    Lesson,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: u64,
    pub speaker: Speaker,
    /// Who spoke, when it isn't the agent we're looking at (peers, channels).
    pub who: String,
    pub text: String,
    pub kind: MsgKind,
    pub time: String,
    pub delivered: bool,
    /// Files sent with this message. At most 10 per message.
    pub attachments: Vec<Attachment>,
}

// ---------------------------------------------------------------- rich message parts

/// The extra structured data behind a tool-call, approval or question message.
/// Kept beside the message (keyed by its id on the agent) so an ordinary text
/// message still carries only its text.
#[derive(Clone, Serialize, Deserialize)]
pub enum MsgPart {
    Tool(ToolCall),
    Approval(Approval),
    Question(Question),
    Memory(crate::memory::ReviewPart),
    BrowserAsk(crate::browsing::BrowserAsk),
    Limit(crate::cap::LimitCard),
    Stuck(crate::stuck::StuckCard),
}

/// One tool the agent ran: a shell command, a query, a file read.
#[derive(Clone, Serialize, Deserialize)]
pub struct ToolCall {
    /// A short verb, e.g. "Ran query".
    pub label: String,
    /// The command or path, shown in monospace.
    pub detail: String,
    pub ok: bool,
    /// How long it took, in milliseconds (0 hides the number).
    pub ms: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalState {
    Pending,
    Allowed,
    Denied,
}

/// One action the agent wants to take that needs the person's yes.
#[derive(Clone, Serialize, Deserialize)]
pub struct Approval {
    pub action: String,
    pub detail: String,
    pub state: ApprovalState,
    /// For a real engine: the permission to give its next run if allowed.
    /// Empty when the action can't be allowed one-off.
    #[serde(default)]
    pub grant: String,
}

/// A question the agent asked, with a few fixed answers to pick from.
#[derive(Clone, Serialize, Deserialize)]
pub struct Question {
    pub prompt: String,
    pub options: Vec<String>,
    pub chosen: Option<usize>,
}

/// A reaction left on a message (a word, not an emoji, so it always draws).
#[derive(Clone, Serialize, Deserialize)]
pub struct Reaction {
    pub label: String,
    pub count: u32,
}

// ---------------------------------------------------------------- queue

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum QueueState {
    #[default]
    Waiting,
    Running,
    Done,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct QueueItem {
    pub id: u64,
    pub text: String,
    pub state: QueueState,
    pub added: String,
    /// Who asked: "You", "Routine · Morning check", a workflow, a room or
    /// another agent. Empty on older saves (shown as "You").
    #[serde(default)]
    pub from: String,
    /// When its run started and ended (unix seconds, 0 = not yet).
    #[serde(default)]
    pub started: i64,
    #[serde(default)]
    pub ended: i64,
    /// The first lines of the answer, once done.
    #[serde(default)]
    pub answer: String,
    /// Why it failed, when it did.
    #[serde(default)]
    pub error: Option<String>,
    /// Why it waits its turn for a shared folder, and since when.
    #[serde(default)]
    pub wait: Option<String>,
    #[serde(default)]
    pub wait_since: i64,
    /// Waiting for an engine's usage limit until then (0 = not), and how
    /// often this job has waited so (limits.rs).
    #[serde(default)]
    pub limit_until: i64,
    #[serde(default)]
    pub limit_tries: u8,
    /// Safety copies of this job's earlier parts, before it waited: the
    /// second opinion reads them all when the job ends.
    #[serde(default)]
    pub parts: Vec<u64>,
    /// How often Rookery picked it up again by itself after being closed
    /// while it ran (once at most; after that it waits for Resume).
    #[serde(default)]
    pub resumed: u8,
}

/// One fact an agent keeps between conversations.
pub use crate::memory::Memory;

// ---------------------------------------------------------------- agent

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reasoning {
    Brisk,
    Standard,
    Deep,
}

impl Reasoning {
    pub fn label(self) -> &'static str {
        match self {
            Reasoning::Brisk => "Brisk",
            Reasoning::Standard => "Standard",
            Reasoning::Deep => "Deep",
        }
    }
}

/// How much an agent may do without asking. Three levels: stay inside the
/// workspace, ask first, or act freely.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Permission {
    Workspace,
    Ask,
    Full,
}

impl Permission {
    pub const ALL: [Permission; 3] = [Permission::Workspace, Permission::Ask, Permission::Full];

    pub fn label(self) -> &'static str {
        match self {
            Permission::Workspace => "Inside its folder",
            Permission::Ask => "Ask me first",
            Permission::Full => "Act freely",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Permission::Workspace => "Edits files in its own folder. Other commands, the network and other folders are refused.",
            Permission::Ask => "Reads its folder. Every change or command waits for your Allow on a card.",
            Permission::Full => "Acts without asking; the engine's own safety review still blocks risky steps.",
        }
    }

    pub fn icon(self) -> crate::icons::Icon {
        match self {
            Permission::Workspace => crate::icons::Icon::Nest,
            Permission::Ask => crate::icons::Icon::Bell,
            Permission::Full => crate::icons::Icon::Spark,
        }
    }
}

/// How many messages can wait for one agent.
pub const QUEUE_LIMIT: usize = 20;

/// How many messages one agent thread keeps in memory. Older ones are dropped
/// once the thread grows past this, so a long session does not grow without
/// bound.
pub const MAX_THREAD_MESSAGES: usize = 500;
/// Finished jobs kept in an agent's queue for the Tasks history.
pub const MAX_DONE_JOBS: usize = 20;

/// A channel author's own queue is shorter.
pub const CHANNEL_QUEUE_LIMIT: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionState {
    Ready,
    Working,
    Paused,
    Stopped,
}

impl SessionState {
    pub fn label(self) -> &'static str {
        match self {
            SessionState::Ready => "Resting",
            SessionState::Working => "Working",
            SessionState::Paused => "Paused",
            SessionState::Stopped => "Stopped",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Agent {
    pub id: u64,
    pub name: String,
    pub handle: String,
    pub role: String,
    pub instructions: String,
    pub seed: u64,
    pub palette: usize,
    pub provider: Provider,
    pub model: String,
    pub reasoning: Reasoning,
    pub permission: Permission,
    pub workspace: String,
    pub context_used: u32,
    pub auto_compact: bool,
    pub compacted: u32,
    /// Tokens the context stood at just after the last compaction, if any.
    /// It will not compact again until the thread has grown past
    /// this by at least minimum growth (see `minimum_growth`).
    pub last_compacted: Option<u32>,
    /// A compaction has been decided on but has not run yet.
    pub compaction_pending: bool,
    pub messages: Vec<Message>,
    pub queue: Vec<QueueItem>,
    pub queue_paused: bool,
    pub session: SessionState,
    pub turns: u32,
    pub work_ticks: u32,
    pub unread: u32,
    pub notify: bool,
    pub browser_on: bool,
    pub archived: bool,
    pub files: Vec<Transfer>,
    /// The unsent message for this agent's composer, so switching agents keeps
    /// each thread's draft apart.
    #[serde(default)]
    pub draft: String,
    /// Structured parts for tool-call, approval and question messages, keyed
    /// by the message id.
    #[serde(default)]
    pub parts: BTreeMap<u64, MsgPart>,
    /// Reactions on any message, keyed by the message id.
    #[serde(default)]
    pub reactions: BTreeMap<u64, Vec<Reaction>>,
    /// Side threads kept beside the main chat.
    #[serde(default)]
    pub threads: Vec<SideThread>,
    /// Earlier conversations, put away whole (convos.rs). The open one is
    /// this agent's own fields: its id, and its name once it has one.
    #[serde(default)]
    pub convos: Vec<crate::convos::Convo>,
    #[serde(default)]
    pub convo: u64,
    #[serde(default)]
    pub convo_title: String,
    /// The engine doesn't have the open conversation: its text goes along
    /// with the next message.
    #[serde(default)]
    pub retell: bool,
    /// The real engine's conversation id, so the next message resumes it.
    #[serde(default)]
    pub engine_session: Option<String>,
    /// A separate engine conversation for each room the agent talks in, so
    /// room talk and your one-to-one chat never share a memory.
    #[serde(default)]
    pub room_sessions: std::collections::HashMap<u64, String>,
    /// The full text of each queued message, keyed by queue item id. The
    /// queue itself only shows a shortened line.
    #[serde(default)]
    pub prompts: BTreeMap<u64, String>,
    /// Actions the person allowed on an approval card, for the next run only.
    #[serde(default)]
    pub grants: Vec<String>,
    /// Pinned agents sit at the top of the list.
    #[serde(default)]
    pub pinned: bool,
    /// Facts the agent keeps between conversations.
    #[serde(default)]
    pub memories: Vec<Memory>,
    /// The brief last put in front of a Codex conversation, so it's sent
    /// again only when it changes.
    #[serde(default)]
    pub brief_sent: String,
    /// Codex reports a resumed conversation's running total, not one turn's:
    /// the last total seen for each conversation (input, cached, output), so
    /// each turn records only what it added.
    #[serde(default)]
    pub codex_totals: std::collections::HashMap<String, [u64; 3]>,
    /// Its room in the house (a key of house::PLACES). None until it moves
    /// in: then a guess from its role, which About can change.
    #[serde(default)]
    pub place: Option<String>,
    /// The agent has its own web browser (off unless you switch it on).
    #[serde(default)]
    pub web: bool,
    /// For Provider::Custom: which of the person's own providers (its id).
    #[serde(default)]
    pub endpoint: u64,
    /// When a run of this agent last started or ended (Unix seconds; 0: never).
    #[serde(default)]
    pub last_active: i64,
    /// Jobs this agent finished without an error, for its room's shelf.
    /// None in a file saved before this was counted: then the jobs with a
    /// recorded cost stand in (real jobs, never guessed).
    #[serde(default)]
    pub jobs_done: Option<u32>,
    /// What its bird wears (a key of alive::bird::Outfit). None until
    /// chosen: then something for its room's work. A word this version
    /// doesn't know is kept as it is and drawn as that guess.
    #[serde(default)]
    pub outfit: Option<String>,
    /// The last memory id handed out, so ids are never reused.
    #[serde(default)]
    pub memory_seq: u64,
    /// 2 once the memory has pins (older saves had none).
    #[serde(default)]
    pub memory_v: u8,
    /// Own-chat turns since the last memory review.
    #[serde(default)]
    pub review_turns: u32,
    /// The newest chat message the last review read.
    #[serde(default)]
    pub reviewed_upto: u64,
    /// Sites an "Ask first" agent's browser may open without asking.
    #[serde(default)]
    pub browser_sites: Vec<String>,
    /// Names of the logins saved for its browser (the values are in the Keychain).
    #[serde(default)]
    pub browser_logins: Vec<String>,
    /// The page its browser was last on.
    #[serde(default)]
    pub browser_url: String,
    #[serde(default)]
    pub browser_title: String,
    /// Its daily spending limit, and whether it is held at it today.
    #[serde(default)]
    pub limit: crate::cap::Limit,
    /// Models to move a job to when its own can't run it, in order.
    #[serde(default)]
    pub backups: Vec<crate::fallback::Backup>,
    /// Set while a job runs on a backup: its own engine, kept aside.
    #[serde(default)]
    pub on_backup: Option<crate::fallback::Home>,
    /// Another agent reads the files it changes before they reach you.
    #[serde(default)]
    pub second_opinion: Option<crate::secondop::Setting>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Transfer {
    pub name: String,
    pub size: String,
    pub to: String,
    pub done: bool,
}

/// The share of the window at which a thread is compacted.
pub const COMPACT_AT: f32 = 0.8;

/// Where the context is left after a compaction runs. 0.31 is a
/// stand-in: the real figure depends on the summary the model returns.
pub const COMPACT_SHARE_AFTER: f32 = 0.31;

/// The least growth that makes another compaction worthwhile:
/// max(1024, 5% of the window) tokens.
pub fn minimum_growth(window: u32) -> u32 {
    (window / 20).max(1024)
}

/// A token is counted for every 4 characters typed.
pub const CHARACTERS_PER_TOKEN: u32 = 4;

/// The window the 80% test is actually taken against. When a provider caps the
/// compactable size, the effective window is that size scaled up by the
/// threshold — never larger than the real window.
pub fn compaction_window(context_window: u32, capped_size: Option<u32>) -> u32 {
    match capped_size {
        None => context_window,
        Some(size) => {
            let scaled = ((size as f32) / COMPACT_AT).ceil() as u32;
            context_window.min(scaled)
        }
    }
}

/// The share of the window in use:
/// 80% when the size is unknown or the window is empty, otherwise the true
/// share (which may exceed 100% while a thread is over-full).
pub fn used_share(used: u32, window: u32) -> f32 {
    if window == 0 {
        COMPACT_AT
    } else {
        used as f32 / window as f32
    }
}

/// What a message is likely to add, in tokens, guessed
/// before sending it.
pub fn estimate_tokens(text: &str) -> u32 {
    ((text.chars().count() as u32) + CHARACTERS_PER_TOKEN - 1) / CHARACTERS_PER_TOKEN
}

/// Whether to compact now, checked in order. Returns why it is
/// waiting, or Ok if it should compact now.
///
///  1. below 80% of the compaction window      -> clear any pending ask
///  2. not grown by minimumGrowth since last time -> wait
pub fn compaction_due(a: &Agent) -> Result<(), String> {
    let window = compaction_window(a.window().max(1), Some(a.provider.info().compact_size));
    let share = used_share(a.context_used, window);

    if share < COMPACT_AT {
        return Err(format!(
            "{}% of the window \u{2014} compacts at {}%",
            (share * 100.0).round() as u32,
            (COMPACT_AT * 100.0) as u32
        ));
    }
    if let Some(last) = a.last_compacted {
        let grown = a.context_used.saturating_sub(last);
        let need = minimum_growth(window);
        if grown < need {
            return Err(format!(
                "waiting for {} more tokens of new work",
                fmt_k(need - grown)
            ));
        }
    }
    Ok(())
}

/// Compact before sending when the message
/// would carry the context past the line. Two extra guards: nothing is
/// predicted while a compaction is pending, and nothing is predicted for a
/// thread that has not grown since its last compaction.
pub fn would_tip_over(a: &Agent, typed: &str) -> bool {
    if a.compaction_pending {
        return false;
    }
    if let Some(last) = a.last_compacted {
        if a.context_used <= last {
            return false;
        }
    }
    let window = compaction_window(a.window().max(1), Some(a.provider.info().compact_size));
    let estimated = a.context_used + estimate_tokens(typed);
    estimated as f32 / window.max(1) as f32 >= COMPACT_AT
}

impl Agent {
    pub fn window(&self) -> u32 {
        self.provider.window()
    }
    pub fn context_share(&self) -> f32 {
        (self.context_used as f32 / self.window().max(1) as f32).clamp(0.0, 1.0)
    }
    pub fn waiting(&self) -> usize {
        self.queue.iter().filter(|q| q.state == QueueState::Waiting).count()
    }
    pub fn running_item(&self) -> Option<&QueueItem> {
        self.queue.iter().find(|q| q.state == QueueState::Running)
    }
    pub fn tint(&self) -> egui::Color32 {
        self.provider.tint()
    }
}

// ---------------------------------------------------------------- channels

#[derive(Clone, Serialize, Deserialize)]
pub struct Channel {
    pub id: u64,
    pub name: String,
    pub topic: String,
    pub members: Vec<u64>,
    pub owner: Option<u64>,
    pub messages: Vec<Message>,
    pub archived: bool,
    pub unread: u32,
    /// Messages an author has lined up here. Two at most
    /// before you have to wait.
    pub author_queue: usize,
    /// Who answers a message with no @mention: every member in turn (true),
    /// or only the owner.
    #[serde(default = "everyone_answers")]
    pub everyone: bool,
    /// Members still to answer the current message, in order.
    #[serde(default)]
    pub round: Vec<u64>,
    /// The message they are answering.
    #[serde(default)]
    pub round_text: String,
    /// What the group works toward and how; every member reads it before
    /// answering.
    #[serde(default)]
    pub mission: String,
    /// The room's board: short notes anyone (person or agent) can add, in
    /// three columns, kept beside the fast-moving chat.
    #[serde(default)]
    pub board: Vec<crate::board::Note>,
    /// Another agent reads the files changed here before they reach you.
    #[serde(default)]
    pub second_opinion: Option<crate::secondop::Setting>,
    /// What the person's latest message here has set going.
    #[serde(default)]
    pub request: crate::mail::RoomRequest,
    /// "Keep what agents learn here in this room": agents' remember goes to
    /// the room's memory, and the room's pinned facts go in every room brief.
    #[serde(default)]
    pub keep_memory: bool,
    #[serde(default)]
    pub memories: Vec<Memory>,
    #[serde(default)]
    pub memory_seq: u64,
    /// Who may use their browser in this room's runs.
    #[serde(default)]
    pub browser: crate::browsing::RoomBrowser,
    /// Whether agents talk to each other on the board, and when not.
    #[serde(default)]
    pub talk: crate::talk::TalkSettings,
}

fn everyone_answers() -> bool {
    true
}

// ---------------------------------------------------------------- browser

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageState {
    Empty,
    Loading,
    Ready,
    Blocked,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tab {
    pub title: String,
    pub url: String,
    pub state: PageState,
    pub scroll: f32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BotStep {
    pub agent: String,
    pub action: String,
    pub detail: String,
    pub ok: bool,
    pub time: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Browser {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub address: String,
    pub inspector: bool,
    pub steps: Vec<BotStep>,
    pub handed_to: Option<u64>,
    pub history: Vec<String>,
    pub hist_pos: usize,
    pub step_cycle: usize,
}

// ---------------------------------------------------------------- nav

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tab_ {
    Agents,
    Channels,
    Projects,
    Browser,
    Tasks,
    Schedule,
    Usage,
    Library,
    Workflows,
    Settings,
}

// ---------------------------------------------------------------- creator

/// The model an agent stores: the typed id for key providers, else the default.
pub fn pick_model(p: Provider, typed: &str) -> String {
    if !typed.trim().is_empty() {
        typed.trim().to_string()
    } else {
        model_name(p)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Draft {
    /// Which room of the house it lives in; None guesses from its job.
    pub place: Option<String>,
    /// What its bird wears; None picks something for its room.
    #[serde(default)]
    pub outfit: Option<String>,
    pub open: bool,
    pub prompt: String,
    pub name: String,
    pub handle: String,
    pub role: String,
    pub instructions: String,
    pub provider: Provider,
    pub reasoning: Reasoning,
    pub permission: Permission,
    pub avatar_seed: u64,
    pub palette: usize,
    pub workspace: String,
    pub review: bool,
    pub step: usize,
    pub auto_compact: bool,
    pub notify: bool,
    pub browser_on: bool,
    /// Section indices the person has opened for editing in review.
    pub opened: [bool; 4],
    /// Set when the builder is editing an existing agent (its id).
    #[serde(default)]
    pub editing: Option<u64>,
    /// The model id, for providers where the person picks one (OpenRouter, DeepSeek).
    #[serde(default)]
    pub model: String,
    /// The person edited the instructions by hand; don't rewrite them.
    #[serde(default)]
    pub custom_instructions: bool,
    /// For Provider::Custom: which of the person's own providers.
    #[serde(default)]
    pub endpoint: u64,
    /// Its daily limit (only the amounts are used).
    #[serde(default)]
    pub limit: crate::cap::Limit,
    /// Its backup models, in order.
    #[serde(default)]
    pub backups: Vec<crate::fallback::Backup>,
    #[serde(default)]
    pub second_opinion: Option<crate::secondop::Setting>,
}

impl Draft {
    pub fn new() -> Draft {
        Draft {
            place: None,
            outfit: None,
            open: false,
            prompt: String::new(),
            name: String::new(),
            handle: String::new(),
            role: String::new(),
            instructions: String::new(),
            provider: Provider::Claude,
            reasoning: Reasoning::Standard,
            permission: Permission::Ask,
            avatar_seed: 1,
            palette: 0,
            workspace: String::new(),
            review: false,
            step: 0,
            auto_compact: true,
            editing: None,
            model: String::new(),
            custom_instructions: false,
            endpoint: 0,
            notify: true,
            browser_on: false,
            opened: [false; 4],
            limit: crate::cap::Limit::default(),
            backups: Vec::new(),
            second_opinion: None,
        }
    }
}

// ---------------------------------------------------------------- routines & library

/// A task or workflow that starts at set times (see routines.rs). It fires
/// only while Rookery is open; missed times are skipped.
#[derive(Clone, Serialize, Deserialize)]
pub struct Routine {
    pub id: u64,
    /// The agent that gets the task, when this doesn't start a workflow.
    pub agent_id: u64,
    pub name: String,
    /// Old free-text schedule, read once by `upgrade_routines`.
    #[serde(default)]
    pub schedule: String,
    #[serde(default)]
    pub when: crate::routines::When,
    /// False for routines saved before they ran on a real clock.
    #[serde(default)]
    pub timed: bool,
    /// The task for the agent, or what a workflow starts with ({{start}}).
    #[serde(default)]
    pub task: String,
    /// Start this workflow instead of an agent task.
    #[serde(default)]
    pub flow_id: Option<u64>,
    pub enabled: bool,
    pub last_run: String,
    #[serde(default = "yes")]
    pub last_ok: bool,
    /// When it last ran (unix seconds, 0 = never).
    #[serde(default)]
    pub last_at: i64,
    /// When it fires next; worked out again on every start.
    #[serde(skip)]
    pub next_due: i64,
    /// What starts it: the clock (default), a new file, a webhook.
    #[serde(default)]
    pub on: crate::triggers::Trigger,
    /// Keep this live page fresh instead of sending a task.
    #[serde(default)]
    pub page_id: Option<u64>,
}

fn yes() -> bool {
    true
}

impl Routine {
    pub fn blank(id: u64, agent_id: u64) -> Routine {
        Routine {
            id,
            agent_id,
            name: String::new(),
            schedule: String::new(),
            when: crate::routines::When::default(),
            timed: true,
            task: String::new(),
            flow_id: None,
            enabled: true,
            last_run: String::new(),
            last_ok: true,
            last_at: 0,
            next_due: 0,
            on: crate::triggers::Trigger::Time,
            page_id: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LibraryKind {
    Skill,
    Plugin,
    Connector,
}

impl LibraryKind {
    pub const ALL: [LibraryKind; 3] =
        [LibraryKind::Skill, LibraryKind::Plugin, LibraryKind::Connector];

    pub fn label(self) -> &'static str {
        match self {
            LibraryKind::Skill => "Skill",
            LibraryKind::Plugin => "Plugin",
            LibraryKind::Connector => "Connector",
        }
    }
}

/// One entry in the Library: a managed skill, a plugin, or a built-in connector.
#[derive(Clone, Serialize, Deserialize)]
pub struct LibraryItem {
    pub id: u64,
    pub name: String,
    pub kind: LibraryKind,
    pub category: String,
    pub blurb: String,
    pub installed: bool,
}

#[derive(Clone, Default)]
pub struct SkillForm {
    pub name: String,
    pub description: String,
    pub body: String,
    pub claude: bool,
    pub codex: bool,
    pub error: String,
}

// ---------------------------------------------------------------- side threads

/// A branch of work kept beside an agent's main chat. It has its own short
/// transcript so a side job does not mix its history with the main thread.
#[derive(Clone, Serialize, Deserialize)]
pub struct SideThread {
    pub id: u64,
    pub title: String,
    pub created: String,
    pub messages: Vec<Message>,
}

pub fn model_name(p: Provider) -> String {
    crate::providers::model_name(p)
}

/// The model to name on the command line, or None to leave the engine's own default.
pub fn chosen_model(p: Provider, stored: &str) -> Option<String> {
    let m = stored.trim();
    if m.is_empty() || m == model_name(p) || m.contains(' ') {
        None
    } else {
        Some(m.to_string())
    }
}

pub(crate) fn shorten(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let t: String = s.chars().take(n.saturating_sub(1)).collect();
        format!("{t}\u{2026}")
    }
}

pub fn fmt_k(n: u32) -> String {
    if n >= 1000 {
        format!("{:.1}k", n as f32 / 1000.0)
    } else {
        format!("{n}")
    }
}

#[cfg(test)]
mod mechanic_tests {
    use super::*;

    /// A throwaway agent on Sol, whose window and compactable size are both
    /// 200,000, so the 80% line sits at 160,000 tokens.
    fn agent(used: u32) -> Agent {
        let mut a = make_agent(
            1,
            "Test",
            "test",
            "Reader",
            Provider::Sol,
            Reasoning::Standard,
            0,
            7,
        );
        a.provider = Provider::Sol;
        a.context_used = used;
        a.auto_compact = true;
        a.last_compacted = None;
        a.compaction_pending = false;
        a
    }

    #[test]
    fn a_capped_size_scales_the_window() {
        assert_eq!(compaction_window(200_000, Some(150_000)), 187_500);
        // A cap bigger than the window cannot widen it.
        assert_eq!(compaction_window(200_000, Some(400_000)), 200_000);
        // No cap at all -> the raw window.
        assert_eq!(compaction_window(200_000, None), 200_000);
        // Sol: 200k window, 200k compactable -> the window is unchanged.
        assert_eq!(compaction_window(200_000, Some(200_000)), 200_000);
    }

    #[test]
    fn an_unknown_window_counts_as_full_not_empty() {
        assert_eq!(used_share(0, 0), COMPACT_AT);
        assert_eq!(used_share(1_000, 0), COMPACT_AT);
        assert_eq!(used_share(100_000, 200_000), 0.5);
    }

    #[test]
    fn minimum_growth_is_a_twentieth_with_a_1024_floor() {
        assert_eq!(minimum_growth(200_000), 10_000);
        assert_eq!(minimum_growth(20_480), 1_024);
        assert_eq!(minimum_growth(1_000), 1_024);
    }

    #[test]
    fn one_token_per_four_characters_rounded_up() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
    }

    #[test]
    fn waits_below_the_line_and_compacts_at_it() {
        assert!(compaction_due(&agent(159_999)).is_err());
        assert!(compaction_due(&agent(160_000)).is_ok());
    }

    #[test]
    fn waits_until_it_has_grown_enough_since_the_last_compaction() {
        let mut a = agent(165_000);
        a.last_compacted = Some(160_000);
        // grown 5,000; needs max(1024, 5% of 200k) = 10,000 -> still waiting
        assert!(compaction_due(&a).is_err());

        let mut b = agent(170_000);
        b.last_compacted = Some(160_000);
        // grown exactly 10,000 -> worth doing
        assert!(compaction_due(&b).is_ok());
    }

    #[test]
    fn the_look_ahead_stays_silent_in_two_cases() {
        let mut pending = agent(100_000);
        pending.compaction_pending = true;
        assert!(!would_tip_over(&pending, &"x".repeat(600_000)));

        let mut flat = agent(190_000);
        flat.last_compacted = Some(190_000);
        assert!(!would_tip_over(&flat, &"x".repeat(600_000)));
    }

    #[test]
    fn the_look_ahead_speaks_when_the_message_would_fill_it() {
        // 100k used + 60k chars (15k tokens) = 115k of 200k -> fine
        assert!(!would_tip_over(&agent(100_000), &"x".repeat(60_000)));
        // 150k used + 15k = 165k of 200k -> past the 160k line
        assert!(would_tip_over(&agent(150_000), &"x".repeat(60_000)));
    }
}
