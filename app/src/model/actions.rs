//! What the person does to an agent: send, queue, steer, stop, resume,
//! compact, and make a new one.

use std::collections::BTreeMap;

use super::*;

impl App {
    /// Calm motion as it applies now: the person's own switch, or the Mac's
    /// Reduce Motion setting.
    pub fn calm_now(&self) -> bool {
        self.calm || crate::theme::mac_reduces_motion()
    }

    // ------------------------------------------------------------ actions

    /// Add a file to the message being written, enforcing the
    /// limits (name, type and path, then the count, then the single-file
    /// size, then the running total) against the draft ceiling of 50. Returns
    /// why it was refused, or Ok.
    pub fn attach(&mut self, file: Attachment) -> Result<(), AttachError> {
        check_attachment_upto(&self.pending, &file, MAX_DRAFT_ATTACHMENTS)?;
        self.pending.push(file);
        Ok(())
    }

    pub fn detach(&mut self, index: usize) {
        if index < self.pending.len() {
            self.pending.remove(index);
        }
    }

    /// Total size of the files waiting to be sent.
    pub fn pending_bytes(&self) -> u64 {
        self.pending.iter().map(|a| a.bytes).sum()
    }

    /// Send the composer's text with its files. A message with files but no
    /// text is allowed.
    pub fn send_composer(&mut self) {
        if self.agents.is_empty() {
            return;
        }
        let idx = self.selected.min(self.agents.len().saturating_sub(1));
        if !self.agents[idx].provider.is_real() && !self.show_placeholders {
            self.seed_counter += 1;
            let id = self.seed_counter;
            let time = self.now_label();
            let who = self.app_name.clone();
            let a = &mut self.agents[idx];
            a.messages.push(Message {
                id,
                speaker: Speaker::System,
                who,
                text: format!(
                    "{} runs on {}, a scripted stand-in that talks to no service. Edit the agent and pick Claude or Codex to give it a real engine. Your message is still in the box.",
                    a.name,
                    a.provider.label()
                ),
                kind: MsgKind::Note,
                time,
                delivered: true,
                attachments: Vec::new(),
            });
            self.say("Pick a real engine for this agent");
            return;
        }
        let text = self.agents[idx].draft.trim().to_string();
        if text.is_empty() && self.pending.is_empty() {
            return;
        }
        let mut files = std::mem::take(&mut self.pending);
        // A message carries at most 10 files; the draft may hold 50. Keep any
        // overflow in the draft rather than dropping it.
        if files.len() > MAX_ATTACHMENTS {
            let tail = files.split_off(MAX_ATTACHMENTS);
            self.pending = tail;
            self.say(format!(
                "{} files stay in the draft \u{2014} a message carries at most {}",
                self.pending.len(),
                MAX_ATTACHMENTS
            ));
        }
        self.agents[idx].draft.clear();
        // a correction or the same request again teaches (only what the person types here)
        self.person_said(idx, &text);
        self.seed_counter += 2;
        let id = self.seed_counter;
        let qid = self.seed_counter + 1;
        let time = self.now_label();
        let working = self.agents[idx].session == SessionState::Working;

        let a = &mut self.agents[idx];
        if a.provider.is_real() {
            let mut prompt = text.clone();
            let paths: Vec<&str> = files.iter().filter_map(|f| f.path.as_deref()).collect();
            if !paths.is_empty() {
                prompt.push_str("\n\nAttached files:");
                for p in paths {
                    prompt.push_str("\n- ");
                    prompt.push_str(p);
                }
            }
            a.prompts.insert(qid, prompt);
        }
        a.messages.push(Message {
            id,
            speaker: Speaker::Me,
            who: "You".into(),
            text: text.clone(),
            kind: MsgKind::Text,
            time: time.clone(),
            delivered: true,
            attachments: files.clone(),
        });
        if working {
            // if the same sender
            // already has an identical message waiting, append to that one
            // rather than adding another; only refuse once the thread is at
            // its limit.
            let queued = "Answer: \u{201c}".to_string() + &shorten(&text, 64) + "\u{201d}";
            if let Some(q) = a
                .queue
                .iter_mut()
                .find(|q| q.state == QueueState::Waiting && q.text == queued)
            {
                q.text.push_str("\n\n");
                q.text.push_str(&queued);
                self.say("Added to the message already waiting");
                return;
            }
            let waiting = a.queue.iter().filter(|q| q.state == QueueState::Waiting).count();
            if waiting >= QUEUE_LIMIT {
                self.say("This agent's queue is full (20). Let it catch up.");
                return;
            }
            a.queue.push(QueueItem {
                id: qid,
                text: queued,
                state: QueueState::Waiting,
                added: time, ..Default::default()
            });
            self.say("Queued behind the current job");
        } else {
            a.session = SessionState::Working;
            a.work_ticks = 0;
            a.queue.push(QueueItem {
                id: qid,
                text: shorten(&text, 70),
                state: QueueState::Running,
                added: time, ..Default::default()
            });
            self.say("Sent to the session");
        }
    }

    /// Move a queued item one slot up (dir < 0) or down (dir > 0).
    pub fn queue_move(&mut self, idx: usize, id: u64, dir: isize) {
        let q = &mut self.agents[idx].queue;
        if let Some(pos) = q.iter().position(|x| x.id == id) {
            let target = if dir < 0 {
                pos.checked_sub(1)
            } else {
                Some(pos + 1)
            };
            if let Some(t) = target {
                if t < q.len() {
                    q.swap(pos, t);
                }
            }
        }
    }

    /// Nudge the running job with a short instruction, the way steering a live
    /// turn works: the message is added to the thread and the job keeps going.
    pub fn steer_agent(&mut self, idx: usize, note: &str) {
        self.seed_counter += 1;
        let id = self.seed_counter;
        let t = self.now_label();
        let a = &mut self.agents[idx];
        a.messages.push(Message {
            id,
            speaker: Speaker::Me,
            who: "You".into(),
            text: format!("Steer: {note}"),
            kind: MsgKind::Text,
            time: t,
            delivered: true,
            attachments: Vec::new(),
        });
        a.work_ticks = 0;
        a.turns += 1;
        self.say("Steering the running job");
    }

    /// Start an empty side thread on an agent with a small seeded exchange.
    pub fn start_side_thread(&mut self, idx: usize) {
        self.seed_counter += 3;
        let id = self.seed_counter - 2;
        let now = self.now_label();
        let title = format!("Side thread {}", id % 1000);
        let aname = self.agents[idx].name.clone();
        let thread = SideThread {
            id,
            title: title.clone(),
            created: now.clone(),
            messages: vec![
                Message {
                    id: id + 1,
                    speaker: Speaker::Me,
                    who: "You".into(),
                    text: "New side thread \u{2014} keep this job off the main chat.".into(),
                    kind: MsgKind::Text,
                    time: now.clone(),
                    delivered: true,
                    attachments: Vec::new(),
                },
                Message {
                    id: id + 2,
                    speaker: Speaker::Agent,
                    who: aname,
                    text: "Started. I'll keep the work and the transcript in this thread.".into(),
                    kind: MsgKind::Text,
                    time: now,
                    delivered: true,
                    attachments: Vec::new(),
                },
            ],
        };
        self.agents[idx].threads.push(thread);
        self.say(format!("Started {title}"));
    }

    pub fn stop_agent(&mut self) {
        if self.agents.is_empty() {
            return;
        }
        let idx = self.selected.min(self.agents.len().saturating_sub(1));
        if self.agents[idx].session != SessionState::Working {
            return;
        }
        self.seed_counter += 1;
        let id = self.seed_counter;
        let t = self.now_label();
        let name = self.app_name.clone();
        let agent_id = self.agents[idx].id;
        if let Some((mut run, _)) = self.runs.remove(&agent_id) {
            run.stop();
            // a stopped run may have changed files too
            self.changes_done(agent_id, None);
        }
        // What the stopped run changed in memory is not kept.
        self.drop_memory(agent_id);
        let a = &mut self.agents[idx];
        a.session = SessionState::Stopped;
        // Put the interrupted job back at the front of the queue, so it runs
        // first when the session is resumed.
        if let Some(pos) = a.queue.iter().position(|q| q.state == QueueState::Running) {
            a.queue[pos].state = QueueState::Waiting;
            let item = a.queue.remove(pos);
            a.queue.insert(0, item);
        }
        a.messages.push(Message {
            id,
            speaker: Speaker::System,
            who: name,
            text: "Stopped by you. The running job went back to the front of the queue; nothing was lost."
                .into(),
            kind: MsgKind::Note,
            time: t,
            delivered: true,
            attachments: Vec::new(),
        });
        self.say("Session stopped");
    }

    pub fn resume_agent(&mut self) {
        if self.agents.is_empty() {
            return;
        }
        let idx = self.selected.min(self.agents.len().saturating_sub(1));
        if self.agents[idx].session == SessionState::Working {
            return;
        }
        // a job paused for going in circles: Resume is its Continue
        let open = self.agents[idx].messages.iter().rev().find(|m| m.kind == MsgKind::Stuck && matches!(self.agents[idx].parts.get(&m.id), Some(MsgPart::Stuck(c)) if c.answered.is_none())).map(|m| m.id);
        if let Some(msg) = open {
            return self.stuck_continue(idx, msg, None);
        }
        self.seed_counter += 1;
        let id = self.seed_counter;
        let t = self.now_label();
        let name = self.app_name.clone();
        let a = &mut self.agents[idx];
        a.session = SessionState::Working;
        a.work_ticks = 0;
        a.messages.push(Message {
            id,
            speaker: Speaker::System,
            who: name,
            text: "Session resumed on the same provider session. The thread picks up where it left off."
                .into(),
            kind: MsgKind::Note,
            time: t,
            delivered: true,
            attachments: Vec::new(),
        });
        if a.queue.iter().all(|q| q.state != QueueState::Running) {
            if let Some(first) = a.queue.iter_mut().find(|q| q.state == QueueState::Waiting) {
                first.state = QueueState::Running;
                // Resume means now, whatever limit it was waiting for
                first.limit_until = 0;
                first.wait = None;
            }
        }
        self.say("Session resumed");
    }

    pub fn compact_now(&mut self) {
        if self.agents.is_empty() {
            return;
        }
        let idx = self.selected.min(self.agents.len().saturating_sub(1));
        self.seed_counter += 1;
        let id = self.seed_counter;
        let t = self.now_label();
        let name = self.app_name.clone();
        let a = &mut self.agents[idx];
        let before = a.context_used;
        a.context_used = (a.context_used as f32 * 0.34) as u32;
        a.compacted += 1;
        let freed = before.saturating_sub(a.context_used);
        a.messages.push(Message {
            id,
            speaker: Speaker::System,
            who: name,
            text: format!(
                "Context compacted by hand: older turns summarised, {} tokens freed. The summary stays in the thread.",
                fmt_k(freed)
            ),
            kind: MsgKind::Compacted,
            time: t,
            delivered: true,
            attachments: Vec::new(),
        });
        self.say("Context compacted");
    }

    pub fn add_agent_from_draft(&mut self) {
        let d = self.draft.clone();
        self.seed_counter += 1;
        let id = self.new_agent_id();
        let provider = d.provider;
        let _win = provider.window();
        let name = if d.name.trim().is_empty() {
            "Newcomer".to_string()
        } else {
            d.name.trim().to_string()
        };
        let handle = if d.handle.trim().is_empty() {
            format!("@{}", name.to_lowercase())
        } else if d.handle.starts_with('@') {
            d.handle.trim().to_string()
        } else {
            format!("@{}", d.handle.trim())
        };
        let role = if d.role.trim().is_empty() {
            "General helper".to_string()
        } else {
            d.role.trim().to_string()
        };
        let instructions = if d.instructions.trim().is_empty() {
            format!(
                "You are {name}. You work in the workspace you are given and you say plainly when you are unsure.\n\nVoice: short sentences, no filler.\nRules: ask before deleting anything; report numbers, not impressions."
            )
        } else {
            d.instructions.trim().to_string()
        };
        let app = self.app_name.clone();
        let agent = Agent {
            id,
            name: name.clone(),
            handle: handle.clone(),
            role: role.clone(),
            instructions,
            seed: d.avatar_seed,
            palette: d.palette,
            provider,
            model: pick_model(provider, &d.model),
            reasoning: d.reasoning,
            permission: d.permission,
            workspace: if d.workspace.trim().is_empty() {
                format!("~/work/{}", name.to_lowercase())
            } else {
                d.workspace.trim().to_string()
            },
            context_used: 320,
            auto_compact: d.auto_compact,
            compacted: 0,
            last_compacted: None,
            compaction_pending: false,
            messages: vec![Message {
                id: self.seed_counter + 900,
                speaker: Speaker::System,
                who: app,
                text: format!(
                    "Created from a prompt. Provider {} \u{00b7} reasoning {}. Instructions saved as 4 sections; the first section is the role.",
                    provider.label(),
                    d.reasoning.label()
                ),
                kind: MsgKind::Note,
                time: self.now_label(),
                delivered: true,
                attachments: Vec::new(),
            }],
            queue: Vec::new(),
            queue_paused: false,
            session: SessionState::Ready,
            turns: 0,
            work_ticks: 0,
            unread: 0,
            notify: d.notify,
            browser_on: d.browser_on,
            web: d.browser_on,
            endpoint: d.endpoint,
            last_active: 0,
            jobs_done: Some(0),
            outfit: d.outfit.clone(),
            memory_seq: 0,
            memory_v: 2,
            review_turns: 0,
            reviewed_upto: 0,
            browser_sites: Vec::new(),
            browser_logins: Vec::new(),
            browser_url: String::new(),
            browser_title: String::new(),
            limit: crate::cap::Limit { usd: d.limit.usd, tokens: d.limit.tokens, ..Default::default() },
            backups: d.backups.clone(),
            on_backup: None,
            second_opinion: None,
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
            place: d.place.clone(),
        };
        self.agents.push(agent);
        self.selected = self.agents.len().saturating_sub(1);
        self.tab = Tab_::Agents;
        self.draft.open = false;
        self.say("Agent created");
    }

}
