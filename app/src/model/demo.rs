//! The seeded demo workspace, and the scripted stand-in agents.

use std::collections::BTreeMap;

use crate::providers::{DetectedServer, Provider};

use super::*;

impl App {
    /// The seeded demo workspace, used by tests and screenshots.
    pub fn demo() -> App {
        let mut rand = 0xC0FFEE_5EED_u64;
        let _ = lcg(&mut rand);

        let mut agents = Vec::new();

        agents.push(make_agent(
            1,
            "Quill",
            "@quill",
            "Reads the codebase and writes the migration",
            Provider::Verse,
            Reasoning::Deep,
            2,
            41,
        ));
        agents.push(make_agent(
            2,
            "Marrow",
            "@marrow",
            "Keeps the release notes and the changelog honest",
            Provider::Lumen,
            Reasoning::Standard,
            4,
            18,
        ));
        agents.push(make_agent(
            3,
            "Pike",
            "@pike",
            "Watches the queue and clears stuck jobs",
            Provider::Kite,
            Reasoning::Brisk,
            0,
            9,
        ));
        agents.push(make_agent(
            4,
            "Sage",
            "@sage",
            "Argues with me about the shape of the schema",
            Provider::Halo,
            Reasoning::Deep,
            6,
            63,
        ));
        agents.push(make_agent(
            5,
            "Tinder",
            "@tinder",
            "Local helper on the small model for quick greps",
            Provider::Local,
            Reasoning::Brisk,
            3,
            6,
        ));
        agents.push(make_agent(
            6,
            "Wren",
            "@wren",
            "Browses pages and brings back the useful bits",
            Provider::Lantern,
            Reasoning::Standard,
            5,
            27,
        ));
        agents.push(make_agent(
            7,
            "Bell",
            "@bell",
            "Halts work when something looks wrong",
            Provider::Ember,
            Reasoning::Standard,
            1,
            12,
        ));

        // Quill is mid-flight so the app opens on something alive.
        agents[0].session = SessionState::Working;
        agents[0].work_ticks = 12;
        agents[0].turns = 14;
        agents[0].queue = vec![
            QueueItem {
                id: 900,
                text: "Then draft the release-note paragraph for the schema change".into(),
                state: QueueState::Waiting,
                added: "09:41".into(), ..Default::default()
            },
            QueueItem {
                id: 901,
                text: "Finally, run the migration on a scratch copy and report row counts".into(),
                state: QueueState::Waiting,
                added: "09:41".into(), ..Default::default()
            },
            QueueItem {
                id: 899,
                text: "Check the three call sites in the payments package".into(),
                state: QueueState::Running,
                added: "09:40".into(), ..Default::default()
            },
            QueueItem {
                id: 898,
                text: "Wait for my approval before touching the orders table".into(),
                state: QueueState::Done,
                added: "09:38".into(), ..Default::default()
            },
        ];

        let mut channels = Vec::new();
        channels.push(Channel {
            id: 1,
            name: "# build-room".into(),
            topic: "Where the tricky changes get chewed over".into(),
            members: vec![1, 2, 3],
            owner: Some(1),
            archived: false,
            unread: 2,
            author_queue: 0,
            everyone: true,
            round: Vec::new(),
            round_text: String::new(),
            mission: String::new(),
            board: Vec::new(),
            second_opinion: None,
            request: Default::default(),
            keep_memory: false,
            memories: Vec::new(),
            memory_seq: 0,
            browser: Default::default(),
            talk: Default::default(),
            messages: vec![
                Message {
                    id: 300,
                    speaker: Speaker::Me,
                    who: "You".into(),
                    text: "The orders table migration is the risky bit. Quill, you own it.".into(),
                    kind: MsgKind::Text,
                    time: "09:32".into(),
                    delivered: true,
                    attachments: Vec::new(),
                },
                Message {
                    id: 301,
                    speaker: Speaker::Peer,
                    who: "Quill".into(),
                    text: "Taking it. Marrow, can you stand behind me on the wording of the rollback plan?".into(),
                    kind: MsgKind::Text,
                    time: "09:33".into(),
                    delivered: true,
                    attachments: Vec::new(),
                },
                Message {
                    id: 302,
                    speaker: Speaker::Peer,
                    who: "Marrow".into(),
                    text: "Yes — I'll keep a paragraph ready and only post it once the row counts look sane.".into(),
                    kind: MsgKind::Text,
                    time: "09:34".into(),
                    delivered: true,
                    attachments: Vec::new(),
                },
                Message {
                    id: 303,
                    speaker: Speaker::System,
                    who: "Rookery".into(),
                    text: "Quill took ownership of this room. Pike is watching the queue and will flag anything stuck for more than 10 minutes.".into(),
                    kind: MsgKind::Note,
                    time: "09:34".into(),
                    delivered: true,
                    attachments: Vec::new(),
                },
                Message {
                    id: 304,
                    speaker: Speaker::Peer,
                    who: "Pike".into(),
                    text: "Queue depth 3, oldest 4 min. Nothing stuck yet.".into(),
                    kind: MsgKind::Text,
                    time: "09:39".into(),
                    delivered: true,
                    attachments: Vec::new(),
                },
            ],
        });
        channels.push(Channel {
            id: 2,
            name: "# research".into(),
            topic: "Pages worth reading, and who read them".into(),
            members: vec![6, 4],
            owner: Some(6),
            archived: false,
            unread: 0,
            author_queue: 0,
            everyone: true,
            round: Vec::new(),
            round_text: String::new(),
            mission: String::new(),
            board: Vec::new(),
            second_opinion: None,
            request: Default::default(),
            keep_memory: false,
            memories: Vec::new(),
            memory_seq: 0,
            browser: Default::default(),
            talk: Default::default(),
            messages: vec![
                Message {
                    id: 310,
                    speaker: Speaker::Peer,
                    who: "Wren".into(),
                    text: "Opened the migration guide and pulled out the three warnings that matter.".into(),
                    kind: MsgKind::Text,
                    time: "09:21".into(),
                    delivered: true,
                    attachments: Vec::new(),
                },
                Message {
                    id: 311,
                    speaker: Speaker::Peer,
                    who: "Wren".into(),
                    text: "migration-guide.html".into(),
                    kind: MsgKind::File,
                    time: "09:22".into(),
                    delivered: true,
                    attachments: Vec::new(),
                },
                Message {
                    id: 312,
                    speaker: Speaker::Peer,
                    who: "Sage".into(),
                    text: "Noted. The second warning is the one that bites us.".into(),
                    kind: MsgKind::Reaction,
                    time: "09:23".into(),
                    delivered: true,
                    attachments: Vec::new(),
                },
            ],
        });
        channels.push(Channel {
            id: 3,
            name: "# ship-room".into(),
            topic: "Archived after the last release".into(),
            members: vec![1, 2],
            owner: Some(2),
            archived: true,
            unread: 0,
            author_queue: 0,
            everyone: true,
            round: Vec::new(),
            round_text: String::new(),
            mission: String::new(),
            board: Vec::new(),
            second_opinion: None,
            request: Default::default(),
            keep_memory: false,
            memories: Vec::new(),
            memory_seq: 0,
            browser: Default::default(),
            talk: Default::default(),
            messages: vec![Message {
                id: 320,
                speaker: Speaker::System,
                who: "Rookery".into(),
                text: "Room archived by you on 3 March. History kept and searchable.".into(),
                kind: MsgKind::Note,
                time: "08:10".into(),
                delivered: true,
                attachments: Vec::new(),
            }],
        });

        let browser = Browser {
            tabs: vec![
                Tab {
                    title: "Migration guide".into(),
                    url: "docs.local/migrate/orders".into(),
                    state: PageState::Ready,
                    scroll: 0.0,
                },
                Tab {
                    title: "Bot log".into(),
                    url: "rookery://bot-log".into(),
                    state: PageState::Ready,
                    scroll: 0.0,
                },
            ],
            active: 0,
            address: "docs.local/migrate/orders".into(),
            inspector: true,
            handed_to: Some(1),
            history: vec![
                "docs.local/migrate/orders".into(),
                "docs.local/migrate/index".into(),
            ],
            hist_pos: 1,
            step_cycle: 3,
            steps: vec![
                BotStep {
                    agent: "Wren".into(),
                    action: "Opened page".into(),
                    detail: "docs.local/migrate/orders".into(),
                    ok: true,
                    time: "09:36:02".into(),
                },
                BotStep {
                    agent: "Quill".into(),
                    action: "Read section".into(),
                    detail: "\u{201c}Rolling back\u{201d}, 3 paragraphs".into(),
                    ok: true,
                    time: "09:36:11".into(),
                },
                BotStep {
                    agent: "Quill".into(),
                    action: "Found element".into(),
                    detail: "#warnings li (3 matches)".into(),
                    ok: true,
                    time: "09:36:19".into(),
                },
                BotStep {
                    agent: "Quill".into(),
                    action: "Copied file".into(),
                    detail: "migration-guide.html \u{2192} workspace".into(),
                    ok: true,
                    time: "09:36:24".into(),
                },
                BotStep {
                    agent: "Bell".into(),
                    action: "Blocked fetch".into(),
                    detail: "third-party tracker, not on the allow list".into(),
                    ok: false,
                    time: "09:36:25".into(),
                },
            ],
        };

        let servers = vec![
            DetectedServer {
                name: "Ollama",
                address: "127.0.0.1:11434",
                models: 4,
                provider: Provider::Local,
            },
            DetectedServer {
                name: "LM Studio",
                address: "127.0.0.1:1234",
                models: 2,
                provider: Provider::Local,
            },
        ];

        // No routines on a fresh install: each one is something you set up.
        let routines: Vec<Routine> = Vec::new();

        let library = vec![
            LibraryItem {
                id: 500,
                name: "openbot-data".into(),
                kind: LibraryKind::Skill,
                category: "Data".into(),
                blurb: "Create and query shared tables in the one database every agent sees.".into(),
                installed: true,
            },
            LibraryItem {
                id: 501,
                name: "site-hosting".into(),
                kind: LibraryKind::Skill,
                category: "Publishing".into(),
                blurb: "Publish a folder as a small read-only site with an owned route.".into(),
                installed: true,
            },
            LibraryItem {
                id: 502,
                name: "release-notes".into(),
                kind: LibraryKind::Skill,
                category: "Writing".into(),
                blurb: "Turn a pile of merged changes into a tidy changelog paragraph.".into(),
                installed: true,
            },
            LibraryItem {
                id: 503,
                name: "code-review".into(),
                kind: LibraryKind::Skill,
                category: "Engineering".into(),
                blurb: "Read a diff and leave line-anchored review notes.".into(),
                installed: false,
            },
            LibraryItem {
                id: 504,
                name: "github".into(),
                kind: LibraryKind::Plugin,
                category: "Developer".into(),
                blurb: "Issues, pull requests and checks as agent tools.".into(),
                installed: true,
            },
            LibraryItem {
                id: 505,
                name: "linear".into(),
                kind: LibraryKind::Plugin,
                category: "Developer".into(),
                blurb: "Read and move issues on a Linear team.".into(),
                installed: false,
            },
            LibraryItem {
                id: 506,
                name: "slack".into(),
                kind: LibraryKind::Plugin,
                category: "Messaging".into(),
                blurb: "Let a Slack workspace reach the agents on this machine.".into(),
                installed: true,
            },
            LibraryItem {
                id: 507,
                name: "postgres".into(),
                kind: LibraryKind::Plugin,
                category: "Data".into(),
                blurb: "Run read-only queries against a Postgres database.".into(),
                installed: false,
            },
            LibraryItem {
                id: 508,
                name: "GitHub".into(),
                kind: LibraryKind::Connector,
                category: "Developer".into(),
                blurb: "Built-in sign-in that turns GitHub into agent tools.".into(),
                installed: true,
            },
            LibraryItem {
                id: 509,
                name: "Google Calendar".into(),
                kind: LibraryKind::Connector,
                category: "Productivity".into(),
                blurb: "Read the week ahead and hold time for focused work.".into(),
                installed: false,
            },
            LibraryItem {
                id: 510,
                name: "Notion".into(),
                kind: LibraryKind::Connector,
                category: "Productivity".into(),
                blurb: "Search and update pages in a Notion workspace.".into(),
                installed: true,
            },
            LibraryItem {
                id: 511,
                name: "Stripe".into(),
                kind: LibraryKind::Connector,
                category: "Billing".into(),
                blurb: "Look up customers, subscriptions and payouts.".into(),
                installed: false,
            },
        ];

        let mut app = App {
            agents,
            channels,
            browser,
            tab: Tab_::Agents,
            selected: 0,
            selected_channel: 0,
            search: String::new(),
            channel_composer: String::new(),
            pending: vec![
                Attachment::new("handover-notes.md", 7_214),
                Attachment::new("staging-schema.png", 486_912),
            ],
            draft: Draft::new(),
            servers,
            routines,
            library,
            flows: Vec::new(),
            flow_sel: 0,
            flow_step_sel: 0,
            flow_jobs: std::collections::HashMap::new(),
            flow_input: String::new(),
            flow_refused: Vec::new(),
            flow_drag_from: None,
            confirm_flow_delete: None,
            flow_pan: (0.0, 0.0),
            routine_form: None,
            confirm_routine_delete: None,
            room_jobs: std::collections::HashMap::new(),
            projects: Default::default(),
            room_wait_told: Default::default(),
            room_send_error: None,
            room_pending: Vec::new(),
            room_secret_ask: None,
            files_open: false,
            room_form: None,
            board_open: true,
            spend: Vec::new(),
            spend_since: None,
            plan_fees: Default::default(),
            spend_day_override: None,
            run_skills: std::collections::HashMap::new(),
            stuck: crate::stuck::Prefs::default(),
            voice: crate::voice::Store::default(),
            stuck_watch: std::collections::HashMap::new(),
            activity: Default::default(),
            usage_ui: Default::default(),
            work: Default::default(),
            board_ui: Default::default(),
            bridge: None,
            bridge_error: None,
            agent_tokens: std::collections::HashMap::new(),
            mail_jobs: std::collections::HashMap::new(),
            mail_groups: std::collections::HashMap::new(),
            house: Default::default(),
            newer_values: Vec::new(),
            comment_jobs: std::collections::HashMap::new(),
            job_places: std::collections::HashMap::new(),
            memory_pending: std::collections::HashMap::new(),
            review: None,
            learn: Default::default(),
            lesson_check: None,
            review_every: crate::memory::REVIEW_DEFAULT,
            snapshot_keep: crate::changes::KEEP_DEFAULT,
            job_costs: Vec::new(),
            bg_routines: false,
            connectors: Vec::new(),
            watching: Default::default(),
            flow_import: None,
            hook_port: 0,
            about_me: String::new(),
            project_facts: String::new(),
            memory_log: Vec::new(),
            browser_waits: Vec::new(),
            browser_runs: Default::default(),
            browser_notes: Default::default(),
            browser_allowed: Default::default(),
            browser_thumbs: Default::default(),
            browser_clear: None,
            login_input: Default::default(),
            site_input: String::new(),
            memory_input: String::new(),
            memory_edit: None,
            show_archived: false,
            toast: None,
            tick: 0,
            acc: 0.0,
            rand,
            app_name: "Rookery".into(),
            right_tab: 0,
            show_diag: false,
            show_names: false,
            onboarded: false,
            onboard_step: 0,
            calm: false,
            moving_faces: true,
            seasons: true,
            custom_providers: Vec::new(),
            catalog: Default::default(),
            provider_form: Default::default(),
            model_search: String::new(),
            side_pane: None,
            side_room: true,
            notices: crate::notify::Prefs::default(),
            banners: Vec::new(),
            focused: true,
            send_with_cmd: false,
            zoom: 1.0,
            text_size: 100,
            export: crate::export::Prefs::default(),
            palette: crate::theme::Palette::default(),
            accent: 0,
            appearance: crate::theme::Appearance::System,
            settings_section: 0,
            overall_usd: None,
            settings_query: String::new(),
            keys_saved: Vec::new(),
            skills: Vec::new(),
            skills_scanned: false,
            skill_form: None,
            confirm_trash: None,
            key_input: std::collections::HashMap::new(),
            compact: false,
            palette_open: false,
            palette_query: String::new(),
            palette_sel: 0,
            palette_focus: false,
            seed_counter: 100,
            agent_ids_used: 0,
            runs: std::collections::HashMap::new(),
            backup_cooldown: Default::default(),
            limit_resets: Default::default(),
            doctor: None,
            shifts: Vec::new(),
            shift_setup: Default::default(),
            awake: None,
            job_models: Default::default(),
            job_budgets: Default::default(),
            notes: Vec::new(),
            reviews: Vec::new(),
            perch_open: false,
            perch_at: None,
            perch_seen_focus: false,
            perch_picture: false,
            browser_watch: Default::default(),
            browser_control: Default::default(),
            browser_checked: Default::default(),
            addon_read: Default::default(),
            addon_jobs: Vec::new(),
            scan_review: None,
            pages: Vec::new(),
            teaching: None,
            recorder: None,
            tool_tries: Default::default(),
            page_jobs: Vec::new(),
            button_jobs: Vec::new(),
            button_said: Default::default(),
            skill_checks: Default::default(),
            auth: std::collections::HashMap::new(),
            auth_checks: Vec::new(),
            login: None,
            login_code: String::new(),
            confirm_delete: None,
            // Tests and screenshots never reroute; main.rs turns this on.
            auth_routed: true,
            show_placeholders: false,
        };
        app.seed_histories();
        app
    }

    fn seed_histories(&mut self) {
        for a in self.agents.iter_mut() {
            let w = a.window();
            a.context_used = (w as f32 * (0.18 + (a.seed % 40) as f32 * 0.016)).min(w as f32 * 0.92) as u32;
            if a.id != 1 {
                a.turns = (a.seed % 7 + 2) as u32;
            }
        }
        self.agents[0].context_used = (self.agents[0].window() as f32 * 0.61) as u32;

        let quill = &mut self.agents[0];
        quill.messages = vec![
            Message {
                id: 100,
                speaker: Speaker::System,
                who: "Rookery".into(),
                text: "Session started on Verse \u{00b7} verse-code-1. Workspace opened at ~/work/orders-migration. Instructions loaded (4 sections).".into(),
                kind: MsgKind::Note,
                time: "09:30".into(),
                delivered: true,
                attachments: Vec::new(),
            },
            Message {
                id: 101,
                speaker: Speaker::Me,
                who: "You".into(),
                text: "Read the orders table migration and tell me what breaks first.".into(),
                kind: MsgKind::Text,
                time: "09:31".into(),
                delivered: true,
                attachments: vec![
                    Attachment::new("orders-migration.sql", 18_432),
                    Attachment::new("rollback-plan.pdf", 1_468_006),
                ],
            },
            Message {
                id: 102,
                speaker: Speaker::Agent,
                who: "Quill".into(),
                text: "Three things break if we run it as written.".into(),
                kind: MsgKind::Text,
                time: "09:33".into(),
                delivered: true,
                attachments: Vec::new(),
            },
            Message {
                id: 103,
                speaker: Speaker::Agent,
                who: "Quill".into(),
                text: "1. The foreign key on order_lines is added before the backfill, so any orphan row aborts the whole transaction.\n2. The index rebuild locks writes for roughly 40 seconds on the current row count.\n3. The rollback drops the new column, which loses everything the backfill wrote.".into(),
                kind: MsgKind::Text,
                time: "09:33".into(),
                delivered: true,
                attachments: Vec::new(),
            },
            Message {
                id: 104,
                speaker: Speaker::Agent,
                who: "Quill".into(),
                text: "Design-notes.md".into(),
                kind: MsgKind::File,
                time: "09:34".into(),
                delivered: true,
                attachments: Vec::new(),
            },
            Message {
                id: 105,
                speaker: Speaker::Me,
                who: "You".into(),
                text: "Fix one and two, and write a rollback that keeps the data.".into(),
                kind: MsgKind::Text,
                time: "09:35".into(),
                delivered: true,
                attachments: Vec::new(),
            },
            Message {
                id: 106,
                speaker: Speaker::Agent,
                who: "Quill".into(),
                text: "On it. I'll backfill first, then attach the key, then rebuild the index in a second transaction. Rollback will copy the column aside rather than drop it.".into(),
                kind: MsgKind::Text,
                time: "09:36".into(),
                delivered: true,
                attachments: Vec::new(),
            },
            Message {
                id: 107,
                speaker: Speaker::System,
                who: "Rookery".into(),
                text: "Context at 61% of the window. Long threads are summarised automatically at 82%.".into(),
                kind: MsgKind::Note,
                time: "09:38".into(),
                delivered: true,
                attachments: Vec::new(),
            },
            Message {
                id: 108,
                speaker: Speaker::Agent,
                who: "Quill".into(),
                text: "Wren sent me the migration guide and I've folded the third warning into the plan.".into(),
                kind: MsgKind::Note,
                time: "09:40".into(),
                delivered: true,
                attachments: Vec::new(),
            },
        ];
        // A few richer messages so the conversation shows tool calls, an
        // approval card, a question card, a code block, and reactions.
        quill.messages.push(Message {
            id: 109,
            speaker: Speaker::Agent,
            who: "Quill".into(),
            text: "Ran query \u{2014} counted orphan rows".into(),
            kind: MsgKind::ToolCall,
            time: "09:42".into(),
            delivered: true,
            attachments: Vec::new(),
        });
        quill.parts.insert(
            109,
            MsgPart::Tool(ToolCall {
                label: "Ran query".into(),
                detail: "psql -c \"select count(*) from order_lines where order_id not in (select id from orders)\"".into(),
                ok: true,
                ms: 412,
            }),
        );
        quill.messages.push(Message {
            id: 110,
            speaker: Speaker::Agent,
            who: "Quill".into(),
            text: "Attach the foreign key now".into(),
            kind: MsgKind::Approval,
            time: "09:43".into(),
            delivered: true,
            attachments: Vec::new(),
        });
        quill.parts.insert(
            110,
            MsgPart::Approval(Approval {
                action: "Attach the foreign key on order_lines".into(),
                detail: "This takes an ACCESS EXCLUSIVE lock on order_lines for about 40 seconds."
                    .into(),
                state: ApprovalState::Pending,
                grant: String::new(),
            }),
        );
        quill.messages.push(Message {
            id: 111,
            speaker: Speaker::Agent,
            who: "Quill".into(),
            text: "How should rollback treat the backfilled column?".into(),
            kind: MsgKind::Question,
            time: "09:44".into(),
            delivered: true,
            attachments: Vec::new(),
        });
        quill.parts.insert(
            111,
            MsgPart::Question(Question {
                prompt: "How should rollback treat the backfilled column?".into(),
                options: vec![
                    "Copy it aside".into(),
                    "Drop it".into(),
                    "Keep both columns".into(),
                ],
                chosen: None,
            }),
        );
        quill.messages.push(Message {
            id: 112,
            speaker: Speaker::Agent,
            who: "Quill".into(),
            text: "alter table order_lines\n  add constraint order_lines_order_fk\n  foreign key (order_id) references orders (id)\n  not valid;\nalter table order_lines validate constraint order_lines_order_fk;".into(),
            kind: MsgKind::Code,
            time: "09:45".into(),
            delivered: true,
            attachments: Vec::new(),
        });
        quill.reactions.insert(
            103,
            vec![Reaction {
                label: "noted".into(),
                count: 1,
            }],
        );
        quill.reactions.insert(
            106,
            vec![Reaction {
                label: "agree".into(),
                count: 2,
            }],
        );
        quill.reactions.insert(
            111,
            vec![Reaction {
                label: "important".into(),
                count: 3,
            }],
        );

        quill.files = vec![
            Transfer {
                name: "design-notes.md".into(),
                size: "12 KB".into(),
                to: "you".into(),
                done: true,
            },
            Transfer {
                name: "orders-migration.patch".into(),
                size: "48 KB".into(),
                to: "workspace".into(),
                done: true,
            },
            Transfer {
                name: "row-counts.csv".into(),
                size: "2 KB".into(),
                to: "you".into(),
                done: false,
            },
        ];

        quill.threads = vec![
            SideThread {
                id: 800,
                title: "Where the orphan rows come from".into(),
                created: "09:37".into(),
                messages: vec![
                    Message {
                        id: 810,
                        speaker: Speaker::Me,
                        who: "You".into(),
                        text: "Where are the orphan rows actually coming from?".into(),
                        kind: MsgKind::Text,
                        time: "09:37".into(),
                        delivered: true,
                        attachments: Vec::new(),
                    },
                    Message {
                        id: 811,
                        speaker: Speaker::Agent,
                        who: "Quill".into(),
                        text: "Mostly test rows from a fixture that never ran. Only 12 look real, all from the March import.".into(),
                        kind: MsgKind::Text,
                        time: "09:38".into(),
                        delivered: true,
                        attachments: Vec::new(),
                    },
                ],
            },
            SideThread {
                id: 801,
                title: "How long the index locks writes".into(),
                created: "09:39".into(),
                messages: vec![
                    Message {
                        id: 812,
                        speaker: Speaker::Me,
                        who: "You".into(),
                        text: "How long will the index rebuild hold writes?".into(),
                        kind: MsgKind::Text,
                        time: "09:39".into(),
                        delivered: true,
                        attachments: Vec::new(),
                    },
                    Message {
                        id: 813,
                        speaker: Speaker::Agent,
                        who: "Quill".into(),
                        text: "About 40 seconds at the current row count. Doing it in a second transaction keeps the first one short.".into(),
                        kind: MsgKind::Text,
                        time: "09:40".into(),
                        delivered: true,
                        attachments: Vec::new(),
                    },
                ],
            },
        ];

        self.agents[1].messages = vec![
            Message {
                id: 200,
                speaker: Speaker::Me,
                who: "You".into(),
                text: "Keep a rollback paragraph ready but don't post it until I say.".into(),
                kind: MsgKind::Text,
                time: "09:20".into(),
                delivered: true,
                attachments: Vec::new(),
            },
            Message {
                id: 201,
                speaker: Speaker::Agent,
                who: "Marrow".into(),
                text: "Ready and held. Two versions: one blunt, one for a wider audience. Say which and I'll post it.".into(),
                kind: MsgKind::Text,
                time: "09:22".into(),
                delivered: true,
                attachments: Vec::new(),
            },
            Message {
                id: 202,
                speaker: Speaker::Agent,
                who: "Marrow".into(),
                text: "rollback-notes.md".into(),
                kind: MsgKind::File,
                time: "09:23".into(),
                delivered: true,
                attachments: Vec::new(),
            },
        ];
        self.agents[1].queue = vec![QueueItem {
            id: 910,
            text: "Post the blunt rollback paragraph to # build-room once Quill reports row counts".into(),
            state: QueueState::Waiting,
            added: "09:23".into(), ..Default::default()
        }];

        self.agents[2].messages = vec![Message {
            id: 250,
            speaker: Speaker::Agent,
            who: "Pike".into(),
            text: "Nothing stuck. Watching 3 jobs across 2 agents.".into(),
            kind: MsgKind::Text,
            time: "09:39".into(),
            delivered: true,
            attachments: Vec::new(),
        }];

        self.agents[3].messages = vec![
            Message {
                id: 260,
                speaker: Speaker::Me,
                who: "You".into(),
                text: "Is a separate table better than a column here?".into(),
                kind: MsgKind::Text,
                time: "09:10".into(),
                delivered: true,
                attachments: Vec::new(),
            },
            Message {
                id: 261,
                speaker: Speaker::Agent,
                who: "Sage".into(),
                text: "A column, unless you expect two addresses per order later. You don't. But the column should be nullable for a full release cycle, or the old reader breaks the moment it deploys.".into(),
                kind: MsgKind::Text,
                time: "09:12".into(),
                delivered: true,
                attachments: Vec::new(),
            },
        ];

        self.agents[5].messages = vec![Message {
            id: 270,
            speaker: Speaker::Agent,
            who: "Wren".into(),
            text: "The guide has a section on partial indexes that Quill hasn't read yet. Shall I hand it over?".into(),
            kind: MsgKind::Text,
            time: "09:37".into(),
            delivered: true,
            attachments: Vec::new(),
        }];
        self.agents[5].unread = 1;
    }

}

// ---------------------------------------------------------------- scripts

pub(super) fn make_agent(
    id: u64,
    name: &str,
    handle: &str,
    role: &str,
    provider: Provider,
    reasoning: Reasoning,
    palette: usize,
    seed: u64,
) -> Agent {
    Agent {
        id,
        name: name.into(),
        handle: handle.into(),
        role: role.into(),
        instructions: format!(
            "You are {name}, a steady pair of hands.\n\nVoice: plain sentences, no flattery, numbers where numbers exist.\n\nRules: never delete anything without asking; if a step is blocked, say what blocked it.\n\nBoundaries: stay inside the workspace you were given. If a request needs the network, say so first."
        ),
        seed,
        palette,
        provider,
        model: model_name(provider),
        reasoning,
        permission: Permission::Ask,
        workspace: format!("~/work/{}", name.to_lowercase()),
        context_used: 0,
        auto_compact: true,
        compacted: 0,
        last_compacted: None,
        compaction_pending: false,
        messages: Vec::new(),
        queue: Vec::new(),
        queue_paused: false,
        session: SessionState::Ready,
        turns: 0,
        work_ticks: 0,
        unread: 0,
        notify: true,
        browser_on: true,
        archived: false,
        files: Vec::new(),
        draft: String::new(),
        parts: BTreeMap::new(),
        reactions: BTreeMap::new(),
        threads: Vec::new(),
        convos: Vec::new(),
            convo: 0,
            convo_title: String::new(),
            retell: false,
            engine_session: None,
        room_sessions: Default::default(),
        prompts: BTreeMap::new(),
            grants: Vec::new(),
            pinned: false,
            memories: Vec::new(),
            brief_sent: String::new(),
            codex_totals: Default::default(),
            place: None,
            web: false,
            endpoint: 0,
            last_active: 0,
            jobs_done: None,
            outfit: None,
            memory_seq: 0,
            memory_v: 2,
            review_turns: 0,
            reviewed_upto: 0,
            browser_sites: Vec::new(),
            browser_logins: Vec::new(),
            browser_url: String::new(),
            browser_title: String::new(),
            limit: crate::cap::Limit::default(),
            backups: Vec::new(),
            on_backup: None,
            second_opinion: None,
    }
}

pub(super) fn scripted_note(a: &Agent) -> String {
    let pick = (a.turns as u64 + a.seed) % 4;
    match pick {
        0 => "Still on it \u{2014} the run is longer than I guessed. No action needed.".into(),
        1 => format!("Working inside {}. Nothing outside the workspace touched.", a.workspace),
        2 => "Paused my own next step until you confirm the last one was right.".into(),
        _ => "Queue is clear on my side. Say the word and I'll take the next job.".into(),
    }
}

pub(super) fn scripted_reply(a: &Agent, task: &str) -> String {
    let short = shorten(task, 60);
    let t = a.turns % 3;
    let opener = match a.reasoning {
        Reasoning::Brisk => "Done.",
        Reasoning::Standard => "Finished that step.",
        Reasoning::Deep => "I went through it twice; here is what holds.",
    };
    match t {
        0 => format!(
            "{opener}\n\n\u{201c}{short}\u{201d} \u{2014} carried out in {}. Result: 41,208 rows checked, 0 orphaned, one index rebuilt in 6 s instead of 40. The patch is next to the notes.",
            a.workspace
        ),
        1 => format!(
            "{opener}\n\n\u{201c}{short}\u{201d} \u{2014} needed one decision from you, so I stopped rather than guessing: the old reader expects a non-null column, and the backfill leaves two nulls. Choose (a) default them, or (b) hold the release one cycle."
        ),
        _ => format!(
            "{opener}\n\n\u{201c}{short}\u{201d} \u{2014} not done. The step needs the network and my instructions say I have to ask first. Say \u{201c}go\u{201d} and I'll fetch it through the browser panel."
        ),
    }
}
