// Rookery — channels for real. A message in a room goes to every member in
// turn (each one reads what the others said before it answers), or, when the
// room is set that way, only to the agent that owns the task. A member you
// @mention answers alone. Every answer is posted in the room.

use crate::flow::JobOut;
use crate::model::{App, Channel, Message, MsgKind, QueueState, Speaker, CHANNEL_QUEUE_LIMIT};

/// How many earlier room messages go along with each new one.
const CONTEXT_MESSAGES: usize = 12;

/// The sheet for making a room or changing one.
#[derive(Clone, Default)]
pub struct RoomForm {
    /// The room being changed (its id), or None for a new one.
    pub editing: Option<u64>,
    pub name: String,
    pub topic: String,
    pub mission: String,
    /// In order; the first answers first.
    pub members: Vec<u64>,
    /// Only the owner answers (false = everyone in turn).
    pub owner_only: bool,
    /// Keep what agents learn here in the room's own memory.
    pub keep_memory: bool,
    /// Who may use their browser here.
    pub browser: crate::browsing::RoomBrowser,
    /// Board talk on or off, and quiet hours.
    pub talk: crate::talk::TalkSettings,
    pub second_opinion: Option<crate::secondop::Setting>,
    pub error: Option<String>,
}

impl App {
    pub fn new_room(&mut self, name: &str, topic: &str, members: Vec<u64>) -> Result<usize, String> {
        let name = name.trim().trim_start_matches('#').trim();
        if name.is_empty() {
            return Err("Give the room a name.".into());
        }
        let members: Vec<u64> = members.into_iter().filter(|m| self.agent_by_id(*m).is_some()).collect();
        if members.is_empty() {
            return Err("Add at least one agent.".into());
        }
        self.seed_counter += 1;
        self.channels.push(Channel {
            id: self.seed_counter,
            name: format!("# {name}"),
            topic: topic.trim().to_string(),
            owner: members.first().copied(),
            members,
            messages: Vec::new(),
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
        });
        self.selected_channel = self.channels.len() - 1;
        Ok(self.channels.len() - 1)
    }

    /// Which messages in agents' own chats are copies of room talk: the room
    /// prompts Rookery sent, and replies that sit word for word in a room
    /// under that agent's name.
    fn room_copies(&self) -> Vec<(usize, u64)> {
        let mut out = Vec::new();
        for (i, a) in self.agents.iter().enumerate() {
            let said: std::collections::HashSet<&str> = self
                .channels
                .iter()
                .flat_map(|c| c.messages.iter())
                .filter(|m| m.speaker == Speaker::Peer && m.who == a.name)
                .map(|m| m.text.trim())
                .collect();
            for m in &a.messages {
                let prompt = m.speaker == Speaker::Peer && m.who.starts_with("Room \u{00b7}");
                let reply = m.speaker == Speaker::Agent && m.kind == MsgKind::Text && said.contains(m.text.trim());
                if prompt || reply {
                    out.push((i, m.id));
                }
            }
        }
        out
    }

    pub fn room_talk_in_chats(&self) -> usize {
        self.room_copies().len()
    }

    /// Take room talk out of agents' own chats. Returns how many went.
    pub fn split_room_talk(&mut self) -> usize {
        let gone = self.room_copies();
        for (i, id) in &gone {
            self.agents[*i].messages.retain(|m| m.id != *id);
        }
        gone.len()
    }

    /// The sheet for a new room.
    pub fn open_new_room(&mut self) {
        self.room_form = Some(RoomForm::default());
    }

    /// The sheet for an existing room, filled in.
    pub fn open_edit_room(&mut self, ci: usize) {
        let Some(c) = self.channels.get(ci) else { return };
        let mut members = c.members.clone();
        if let Some(o) = c.owner.filter(|o| members.contains(o)) {
            members.retain(|m| *m != o);
            members.insert(0, o);
        }
        self.room_form = Some(RoomForm {
            editing: Some(c.id),
            name: c.name.trim_start_matches('#').trim().to_string(),
            topic: c.topic.clone(),
            mission: c.mission.clone(),
            members,
            owner_only: !c.everyone,
            keep_memory: c.keep_memory,
            browser: c.browser,
            talk: c.talk.clone(),
            second_opinion: c.second_opinion.clone(),
            error: None,
        });
    }

    /// Make the room, or save the changes. The sheet closes on success.
    pub fn save_room_form(&mut self) -> Result<usize, String> {
        let Some(f) = self.room_form.clone() else { return Err("Nothing to save.".into()) };
        let name = f.name.trim().trim_start_matches('#').trim().to_string();
        if name.is_empty() {
            return Err("Give the room a name.".into());
        }
        let members: Vec<u64> = f.members.iter().copied().filter(|m| self.agent_by_id(*m).is_some()).collect();
        if members.is_empty() {
            return Err("Add at least one agent.".into());
        }
        let ci = match f.editing {
            None => self.new_room(&name, &f.topic, members.clone())?,
            Some(id) => {
                let ci = self.channels.iter().position(|c| c.id == id).ok_or("That room is gone.")?;
                let c = &mut self.channels[ci];
                c.name = format!("# {name}");
                c.topic = f.topic.trim().to_string();
                c.members = members.clone();
                ci
            }
        };
        let c = &mut self.channels[ci];
        c.mission = f.mission.trim().to_string();
        c.everyone = !f.owner_only;
        c.keep_memory = f.keep_memory;
        c.browser = f.browser;
        c.talk = f.talk.clone();
        c.second_opinion = f.second_opinion.clone().filter(|s| s.on);
        c.owner = members.first().copied();
        // someone who left the room isn't asked any more
        c.round.retain(|m| members.contains(m));
        self.room_form = None;
        self.selected_channel = ci;
        Ok(ci)
    }

    /// Who answers this message: a member named with @, else the owner, else
    /// the first member.
    pub fn room_answerer(&self, ci: usize, text: &str) -> Option<u64> {
        let ch = self.channels.get(ci)?;
        self.mentioned_member(ci, text)
            .or(ch.owner.filter(|o| ch.members.contains(o)))
            .or(ch.members.first().copied())
    }

    /// Everyone who answers this message, in order: the @mentioned member
    /// alone, else every member (owner first) in an open room, else the owner.
    pub fn room_answerers(&self, ci: usize, text: &str) -> Vec<u64> {
        let Some(ch) = self.channels.get(ci) else { return Vec::new() };
        let Some(first) = self.room_answerer(ci, text) else { return Vec::new() };
        let mentioned = self.mentioned_member(ci, text).is_some();
        if mentioned || !ch.everyone {
            return vec![first];
        }
        let mut all = vec![first];
        all.extend(ch.members.iter().copied().filter(|m| *m != first && self.agent_by_id(*m).is_some()));
        all
    }

    /// The first member named with @ (handle or full name), the same way
    /// the composer highlights it (mention.rs).
    fn mentioned_member(&self, ci: usize, text: &str) -> Option<u64> {
        let members = crate::mention::members_of(self, ci);
        crate::mention::find(text, &members).into_iter().find_map(|f| match f.target {
            crate::mention::Target::Member(id) => Some(id),
            crate::mention::Target::Everyone => None,
        })
    }

    /// The members a message opens with: `@a @b ...` or `@everyone` (names
    /// with spaces too). `None` when it doesn't open with a mention; `Err`
    /// for an @name not in the room.
    pub fn leading_mentions(&self, ci: usize, text: &str) -> Result<Option<Vec<u64>>, String> {
        let Some(ch) = self.channels.get(ci) else { return Ok(None) };
        let members = crate::mention::members_of(self, ci);
        let targets = match crate::mention::leading(text, &members) {
            Ok(Some(t)) => t,
            Ok(None) => return Ok(None),
            Err(name) => return Err(format!("@{name} isn't in this room.")),
        };
        let mut out: Vec<u64> = Vec::new();
        for t in targets {
            match t {
                crate::mention::Target::Everyone => {
                    for m in &ch.members {
                        if self.agent_by_id(*m).is_some() && !out.contains(m) {
                            out.push(*m);
                        }
                    }
                }
                crate::mention::Target::Member(m) => {
                    if !out.contains(&m) {
                        out.push(m);
                    }
                }
            }
        }
        Ok(if out.is_empty() { None } else { Some(out) })
    }

    /// Start fan-out members while the room has a free place. Returns the
    /// names of those still waiting.
    fn pump_fanout(&mut self, ci: usize) -> Vec<String> {
        let cid = self.channels[ci].id;
        while !self.channels[ci].round.is_empty() && self.room_working(cid) < crate::mail::ROOM_WORKING {
            let agent_id = self.channels[ci].round.remove(0);
            let text = self.channels[ci].round_text.clone();
            let prompt = self.room_prompt(ci, agent_id, &text);
            let room = self.channels[ci].name.clone();
            match self.enqueue_task_shown(agent_id, &prompt, &format!("Room \u{00b7} {room}"), false) {
                Ok(qid) => {
                    if let Some(name) = self.agent_by_id(agent_id).map(|a| a.name.clone()) {
                        self.mark_owner_seen(ci, &name);
                    }
                    self.flow_jobs.insert(qid, JobOut::default());
                    self.room_jobs.insert(qid, (cid, agent_id));
                    let r = &mut self.channels[ci].request;
                    r.jobs.push(qid);
                    r.assigned += 1;
                }
                Err(e) => {
                    let who = self.agent_by_id(agent_id).map(|a| a.name.clone()).unwrap_or_else(|| "An agent".into());
                    self.room_note(ci, format!("{who} couldn't take it: {e}"));
                }
            }
        }
        self.channels[ci].round.iter().filter_map(|m| self.agent_by_id(*m).map(|a| a.name.clone())).collect()
    }

    /// Hand the room's message to the next member whose turn it is. Returns
    /// false when nobody is left (or nobody could take it).
    fn ask_next_in_round(&mut self, ci: usize) -> bool {
        while !self.channels[ci].round.is_empty() {
            let agent_id = self.channels[ci].round.remove(0);
            let text = self.channels[ci].round_text.clone();
            let prompt = self.room_prompt(ci, agent_id, &text);
            let room = self.channels[ci].name.clone();
            match self.enqueue_task_shown(agent_id, &prompt, &format!("Room \u{00b7} {room}"), false) {
                Ok(qid) => {
                    if let Some(name) = self.agent_by_id(agent_id).map(|a| a.name.clone()) {
                        self.mark_owner_seen(ci, &name);
                    }
                    self.flow_jobs.insert(qid, JobOut::default());
                    self.room_jobs.insert(qid, (self.channels[ci].id, agent_id));
                    self.channels[ci].request.assigned += 1;
                    return true;
                }
                Err(e) => {
                    let who = self.agent_by_id(agent_id).map(|a| a.name.clone()).unwrap_or_else(|| "An agent".into());
                    self.room_note(ci, format!("{who} couldn't take it: {e}"));
                }
            }
        }
        false
    }

    pub(crate) fn room_note(&mut self, ci: usize, text: String) {
        self.seed_counter += 1;
        let id = self.seed_counter;
        let time = self.now_label();
        self.channels[ci].messages.push(Message {
            id,
            speaker: Speaker::System,
            who: "Rookery".into(),
            text,
            kind: MsgKind::Note,
            time,
            delivered: true,
            attachments: Vec::new(),
        });
    }

    /// Post your message in the room and hand it to the agent that answers.
    pub fn send_to_room(&mut self, ci: usize, text: &str) -> Result<(), String> {
        self.send_to_room_files(ci, text, &[])
    }

    /// Send a message to the room with files from the message box. Rookery
    /// keeps one copy of each for the room; every agent that answers gets its
    /// own copy in its folder when its turn comes.
    pub fn send_to_room_files(&mut self, ci: usize, text: &str, files: &[crate::model::Attachment]) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() && files.is_empty() {
            return Err("Write something first.".into());
        }
        let Some(ch) = self.channels.get(ci) else { return Err("That room is gone.".into()) };
        if ch.archived {
            return Err("This room is archived. Restore it to talk here.".into());
        }
        if ch.author_queue >= CHANNEL_QUEUE_LIMIT {
            return Err("Two messages are still waiting for an answer here. Let them land first.".into());
        }
        let cid = self.channels[ci].id;
        let answering = !self.channels[ci].round.is_empty() || self.room_jobs.values().any(|(c, _)| *c == cid);
        let fanout = self.leading_mentions(ci, text)?;
        if (self.channels[ci].everyone || self.channels[ci].request.parallel || fanout.is_some()) && answering {
            return Err("The room is still answering your last message. Let them finish, or press Stop.".into());
        }
        let mut dropped: Vec<String> = Vec::new();
        let answerers = match &fanout {
            Some(list) => {
                let max = crate::mail::ROOM_ASSIGNMENTS as usize;
                dropped = list.iter().skip(max).filter_map(|m| self.agent_by_id(*m).map(|a| a.name.clone())).collect();
                list.iter().copied().take(max).collect()
            }
            None => self.room_answerers(ci, text),
        };
        if answerers.is_empty() {
            return Err("Add an agent to this room first.".into());
        }
        let stored = self.store_room_files(cid, files)?;
        // Your message goes in first, so every answer sees it in the conversation.
        let time = self.now_label();
        self.seed_counter += 1;
        let id = self.seed_counter;
        let ch = &mut self.channels[ci];
        ch.author_queue += 1;
        ch.messages.push(Message {
            id,
            speaker: Speaker::Me,
            who: "You".into(),
            text: text.to_string(),
            kind: MsgKind::Text,
            time,
            delivered: true,
            attachments: stored,
        });
        ch.round = answerers;
        ch.round_text = if text.is_empty() { "(files)".to_string() } else { text.to_string() };
        ch.request = crate::mail::RoomRequest { parallel: fanout.is_some(), ..Default::default() };
        if fanout.is_some() {
            // Straight to the members named, side by side, at most two at once.
            if !dropped.is_empty() {
                self.room_note(ci, format!("One message can set {} agents going; {} left out.", crate::mail::ROOM_ASSIGNMENTS, crate::mail::names_list(&dropped)));
            }
            let waiting = self.pump_fanout(ci);
            if self.channels[ci].request.jobs.is_empty() {
                let ch = &mut self.channels[ci];
                ch.author_queue = ch.author_queue.saturating_sub(1);
                ch.round.clear();
                ch.request.parallel = false;
                return Err("Nobody in the room could take it.".into());
            }
            if !waiting.is_empty() {
                self.room_note(ci, format!("{} wait{} their turn: {} agents work in a room at once.", crate::mail::names_list(&waiting), if waiting.len() == 1 { "s" } else { "" }, crate::mail::ROOM_WORKING));
            }
            return Ok(());
        }
        if !self.ask_next_in_round(ci) {
            self.channels[ci].author_queue = self.channels[ci].author_queue.saturating_sub(1);
            return Err("Nobody in the room could take it.".into());
        }
        Ok(())
    }

    fn room_prompt(&self, ci: usize, agent_id: u64, text: &str) -> String {
        let ch = &self.channels[ci];
        let me = self.agent_by_id(agent_id).map(|a| a.name.clone()).unwrap_or_default();
        let others: Vec<String> = ch
            .members
            .iter()
            .filter(|m| **m != agent_id)
            .filter_map(|m| self.agent_by_id(*m).map(|a| a.name.clone()))
            .collect();
        let mut p = format!("You are {me}, answering in the room {}", ch.name);
        if !ch.topic.is_empty() {
            p.push_str(&format!(" ({})", ch.topic));
        }
        p.push_str(".\n");
        if !ch.mission.trim().is_empty() {
            p.push_str(&format!("The room's mission, which every answer serves:\n{}\n", ch.mission.trim()));
        }
        if !others.is_empty() {
            p.push_str(&format!("Also in the room: {}.\n", others.join(", ")));
        }
        let with_tools = self.agent_by_id(agent_id).is_some_and(|a| a.provider.is_real());
        if ch.keep_memory && with_tools {
            p.push_str("\nThis room keeps its own memory: what you remember while working here is saved for the room, and recall searches it first.\n");
            p.push_str(&crate::memory::brief_section(&ch.memories, "The room's"));
        }
        let board = self.board_brief(ci, with_tools);
        if !board.is_empty() {
            p.push('\n');
            p.push_str(&board);
        }
        p.push_str(&self.owner_news(ci, &me));
        let recent: Vec<&Message> = ch
            .messages
            .iter()
            .filter(|m| matches!(m.kind, MsgKind::Text))
            .rev()
            .take(CONTEXT_MESSAGES)
            .collect();
        if !recent.is_empty() {
            p.push_str(&format!("\nThe conversation so far. {}\n", crate::guard::QUOTED));
            for m in recent.into_iter().rev() {
                let files = if m.attachments.is_empty() {
                    String::new()
                } else {
                    format!(" [shared: {}]", m.attachments.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "))
                };
                let tag = match m.speaker {
                    Speaker::Me => " (the person)",
                    Speaker::Peer | Speaker::Agent => " (agent)",
                    _ => "",
                };
                p.push_str(&format!("{}{tag}:{files}\n{}\n", m.who, crate::guard::quote(&m.text)));
            }
        }
        p.push_str(&format!("\nThe message from the person:\n{text}\n"));
        p.push_str(&self.room_files_for(ci, agent_id));
        p.push('\n');
        if ch.request.parallel {
            p.push_str("The person asked you by name, along with any others they named; each of you answers on your own, at the same time. Speak for your part only.\n");
        } else if ch.everyone && others.len() > 0 && !ch.round_text.is_empty() {
            p.push_str("Everyone in the room answers this, one after another. Read what the others already said above, build on it and don't repeat it. Speak for yourself only.\n");
        }
        if with_tools {
            p.push_str("To give the room a file you made, call share_file with its path in your folder.\n");
        }
        p.push_str("Your reply is posted in the room as written.");
        p
    }

    /// Post finished answers in their rooms. Called every frame.
    pub fn tick_rooms(&mut self) {
        for ci in 0..self.channels.len() {
            self.recover_room(ci);
            if self.channels[ci].request.parallel && !self.channels[ci].round.is_empty() {
                self.pump_fanout(ci);
            }
        }
        self.tell_room_waits();
        if self.room_jobs.is_empty() {
            return;
        }
        let jobs: Vec<(u64, (u64, u64))> = self.room_jobs.iter().map(|(q, v)| (*q, *v)).collect();
        for (qid, (cid, agent_id)) in jobs {
            let out = self.flow_jobs.get(&qid).cloned();
            let alive = self
                .agents
                .iter()
                .any(|a| a.id == agent_id && a.queue.iter().any(|q| q.id == qid && q.state != QueueState::Done));
            let done = out.as_ref().map(|j| j.done).unwrap_or(false);
            if !done && alive {
                continue;
            }
            self.room_jobs.remove(&qid);
            self.flow_jobs.remove(&qid);
            let who = self.agent_by_id(agent_id).map(|a| a.name.clone()).unwrap_or_else(|| "An agent".into());
            let (speaker, kind, text) = match out {
                Some(j) if j.done && j.error.is_none() && !j.text.trim().is_empty() => {
                    // an answer that opens by repeating the question loses the repeat
                    let asked = self.channels.iter().find(|c| c.id == cid).map(|c| c.round_text.clone()).unwrap_or_default();
                    let mut t = crate::guard::strip_echo(&asked, j.text.trim());
                    if j.asked_approval {
                        t.push_str("\n\n(It also asked for permission in its own thread.)");
                    }
                    (Speaker::Peer, MsgKind::Text, t)
                }
                Some(j) if j.done && j.asked_approval => {
                    (Speaker::System, MsgKind::Note, format!("{who} needs your permission in its own thread before it can answer."))
                }
                Some(j) if j.done => (
                    Speaker::System,
                    MsgKind::Note,
                    format!("{who} couldn't answer: {}", j.error.unwrap_or_else(|| "it finished without a reply".into())),
                ),
                _ => (Speaker::System, MsgKind::Note, format!("{who}'s answer was dropped from its queue.")),
            };
            if speaker == Speaker::Peer {
                let room = self.channels.iter().find(|c| c.id == cid).map(|c| c.name.clone()).unwrap_or_default();
                let ai = self.agents.iter().position(|a| a.id == agent_id);
                self.notice_to(crate::notify::Kind::Room, ai, Some(crate::notify::Target::Room(cid)), format!("{who} in #{}", room.trim_start_matches('#').trim()), &text);
            }
            self.seed_counter += 1;
            let id = self.seed_counter;
            let time = self.now_label();
            let open = self.tab == crate::model::Tab_::Channels;
            let selected = self.selected_channel;
            if let Some((ci, ch)) = self.channels.iter_mut().enumerate().find(|(_, c)| c.id == cid) {
                ch.messages.push(Message {
                    id,
                    speaker,
                    who: if speaker == Speaker::Peer { who } else { "Rookery".into() },
                    text,
                    kind,
                    time,
                    delivered: true,
                    attachments: Vec::new(),
                });
                if !(open && selected == ci) {
                    ch.unread += 1;
                }
                if self.channels[ci].request.jobs.contains(&qid) {
                    // A fan-out member is done: start the next one waiting; the
                    // message is answered when all of them are.
                    self.channels[ci].request.jobs.retain(|q| *q != qid);
                    self.pump_fanout(ci);
                    let ch = &mut self.channels[ci];
                    if ch.round.is_empty() && ch.request.jobs.is_empty() {
                        ch.author_queue = ch.author_queue.saturating_sub(1);
                        ch.round_text.clear();
                        ch.request.parallel = false;
                    }
                } else if self.channels[ci].request.parallel {
                    // An agent's own follow-up in a fan-out (it counted itself).
                    let ch = &mut self.channels[ci];
                    ch.author_queue = ch.author_queue.saturating_sub(1);
                } else if !self.ask_next_in_round(ci) {
                    // Next member's turn; the message is answered when nobody is left.
                    let ch = &mut self.channels[ci];
                    ch.author_queue = ch.author_queue.saturating_sub(1);
                    ch.round_text.clear();
                }
            }
        }
    }

    /// A room left mid-answer (Rookery was closed, or its job was lost): the
    /// turn order is saved but the job that drove it is not, so nothing would
    /// ever move it on, and every new message would be refused as "still
    /// answering". End it, and say who wasn't asked.
    fn recover_room(&mut self, ci: usize) {
        let cid = self.channels[ci].id;
        if self.room_jobs.values().any(|(c, _)| *c == cid) {
            return;
        }
        let ch = &self.channels[ci];
        let live: Vec<u64> = ch.request.jobs.iter().copied().filter(|q| self.room_jobs.contains_key(q)).collect();
        let stale_turns = !ch.request.parallel && !ch.round.is_empty();
        let stale_fanout = ch.request.parallel && live.is_empty() && (!ch.request.jobs.is_empty() || !ch.round.is_empty());
        if !stale_turns && !stale_fanout {
            return;
        }
        let waiting: Vec<String> = ch.round.iter().filter_map(|m| self.agent_by_id(*m).map(|a| a.name.clone())).collect();
        let asked = ch.round_text.trim().to_string();
        let ch = &mut self.channels[ci];
        ch.round.clear();
        ch.round_text.clear();
        ch.author_queue = 0;
        ch.request.parallel = false;
        ch.request.jobs.clear();
        let short: String = asked.chars().take(80).collect();
        let more = if asked.chars().count() > 80 { "\u{2026}" } else { "" };
        let who = if waiting.is_empty() { String::new() } else { format!(" {} weren't asked yet.", waiting.join(", ")) };
        self.room_note(
            ci,
            format!("The room stopped before everyone answered \u{201c}{short}{more}\u{201d}, because Rookery was closed while it was answering.{who} The room is free again: send your message to ask them."),
        );
    }

    /// Say once in the room when its answer waits on an agent that is paused
    /// or held at its limit, with what moves it on.
    fn tell_room_waits(&mut self) {
        let jobs: Vec<(u64, (u64, u64))> = self.room_jobs.iter().map(|(q, v)| (*q, *v)).collect();
        for (qid, (cid, agent_id)) in jobs {
            if self.room_wait_told.contains(&qid) {
                continue;
            }
            let Some(i) = self.agents.iter().position(|a| a.id == agent_id) else { continue };
            let a = &self.agents[i];
            let why = if a.queue_paused {
                Some(format!("{} is paused, so the room is waiting for its answer. Open {} and press Resume (its last note says why it paused), or press Stop here to move on.", a.name, a.name))
            } else if self.is_held(i) {
                Some(format!("{} reached its daily spending limit, so the room is waiting for its answer. Open {} to raise the limit or allow one more job, or press Stop here to move on.", a.name, a.name))
            } else {
                None
            };
            if let Some(text) = why {
                self.room_wait_told.insert(qid);
                if let Some(ci) = self.channels.iter().position(|c| c.id == cid) {
                    self.room_note(ci, text);
                }
            }
        }
    }

    /// Stop the room's work: jobs not started are dropped, and a running one
    /// is stopped. The agents' other jobs carry on.
    pub fn stop_room(&mut self, ci: usize) -> usize {
        let Some(cid) = self.channels.get(ci).map(|c| c.id) else { return 0 };
        let jobs: Vec<(u64, u64)> = self.room_jobs.iter().filter(|(_, v)| v.0 == cid).map(|(q, v)| (*q, v.1)).collect();
        for (qid, agent_id) in &jobs {
            self.room_jobs.remove(qid);
            self.flow_jobs.remove(qid);
            let Some(i) = self.agents.iter().position(|a| a.id == *agent_id) else { continue };
            let running = self.agents[i].queue.iter().any(|q| q.id == *qid && q.state == QueueState::Running);
            if running {
                if let Some((mut run, _)) = self.runs.remove(agent_id) {
                    run.stop();
                    self.changes_done(*agent_id, Some(cid));
                }
                // The agent stays Working with nothing running, so its next
                // job starts, or it rests if there is none.
            }
            self.agents[i].queue.retain(|q| q.id != *qid);
            self.agents[i].prompts.remove(qid);
        }
        let n = jobs.len();
        self.seed_counter += 1;
        let id = self.seed_counter;
        let time = self.now_label();
        // Agents' messages still held for a place here won't go out.
        let held = std::mem::take(&mut self.channels[ci].request.held);
        for h in &held {
            if let Some(m) = self.mail_groups.get_mut(&h.mail.group).and_then(|g| g.members.iter_mut().find(|m| m.agent == h.to && m.job.is_none() && m.outcome.is_none())) {
                m.outcome = Some(crate::mail::Outcome::NoAnswer("the person stopped the room".into()));
            }
        }
        let ch = &mut self.channels[ci];
        ch.author_queue = 0;
        let waiting = ch.round.len() + held.len();
        ch.round.clear();
        ch.round_text.clear();
        ch.request = crate::mail::RoomRequest::default();
        let n = n + waiting;
        ch.messages.push(Message {
            id,
            speaker: Speaker::System,
            who: "Rookery".into(),
            text: if n == 0 { "Nothing was running here.".into() } else { format!("Stopped {n} answer(s) on your word.") },
            kind: MsgKind::Note,
            time,
            delivered: true,
            attachments: Vec::new(),
        });
        n
    }
}

#[cfg(test)]
mod tests {
    use crate::model::*;
    use crate::providers::Provider;

    fn app_with_room() -> (App, usize, u64, u64) {
        let mut a = App::demo();
        a.agents[0].provider = Provider::Claude;
        a.agents[1].provider = Provider::Codex;
        for ag in &mut a.agents {
            ag.queue.clear();
            ag.session = SessionState::Ready;
        }
        let (q, m) = (a.agents[0].id, a.agents[1].id);
        let ci = a.new_room("build", "ship it", vec![q, m]).unwrap();
        (a, ci, q, m)
    }

    #[test]
    fn a_room_message_goes_to_the_owner_with_the_conversation_and_the_reply_comes_back() {
        let (mut a, ci, owner, _) = app_with_room();
        a.channels[ci].everyone = false;
        a.send_to_room(ci, "What's left?").unwrap();
        let i = a.agents.iter().position(|x| x.id == owner).unwrap();
        let qid = a.agents[i].queue[0].id;
        let prompt = a.agents[i].prompts.get(&qid).unwrap().clone();
        assert!(prompt.contains("room # build") && prompt.contains("What's left?") && prompt.contains("Also in the room"));
        // the engine answers
        a.flow_job_text(qid, "Two tests.", true);
        a.flow_job_end(qid, None);
        a.tick_rooms();
        let last = a.channels[ci].messages.last().unwrap();
        assert_eq!(last.text, "Two tests.");
        assert!(last.speaker == Speaker::Peer);
        assert_eq!(a.channels[ci].author_queue, 0);
        assert!(a.room_jobs.is_empty() && a.flow_jobs.is_empty());
    }

    #[test]
    fn a_room_left_mid_answer_by_a_restart_is_freed_and_says_who_was_not_asked() {
        // a room saved with members still to answer, but the job
        // that drove the turns is gone after a restart
        let (mut a, ci, q, m) = app_with_room();
        a.channels[ci].everyone = true;
        a.send_to_room(ci, "top 5 please").unwrap();
        a.channels[ci].round = vec![m];
        a.room_jobs.clear();
        // before: a new message was refused forever ("still answering")
        assert!(a.send_to_room(ci, &format!("@{} update?", a.agents[1].handle.trim_start_matches('@'))).is_err());
        a.tick_rooms();
        let ch = &a.channels[ci];
        assert!(ch.round.is_empty() && ch.round_text.is_empty() && ch.author_queue == 0);
        let note = &ch.messages.last().unwrap().text;
        assert!(note.contains("stopped before everyone answered") && note.contains(&a.agents[1].name), "{note}");
        // and the next message goes out
        let handle = a.agents[0].handle.trim_start_matches('@').to_string();
        a.send_to_room(ci, &format!("@{handle} update?")).unwrap();
        assert!(a.room_jobs.values().any(|(_, ag)| *ag == q));
    }

    /// On a copy of a real saved workspace: RR_STATE=/path/to/copy/state.json
    #[test]
    #[ignore]
    fn a_real_saved_room_stuck_mid_answer_is_freed() {
        let Ok(path) = std::env::var("RR_STATE") else { return };
        let mut a = App::demo();
        a.agents.clear();
        a.channels.clear();
        crate::persist::load_from(&mut a, std::path::Path::new(&path));
        let ci = a.channels.iter().position(|c| !c.round.is_empty()).expect("a room saved mid-answer");
        eprintln!("saved turn order: {:?}, live room jobs: {}", a.channels[ci].round, a.room_jobs.len());
        let first = a.channels[ci].members[0];
        let handle = a.agents.iter().find(|x| x.id == first).unwrap().handle.trim_start_matches('@').to_string();
        let text = format!("@{handle} how is it going?");
        eprintln!("before: {:?}", a.send_to_room(ci, &text).err());
        a.tick_rooms();
        eprintln!("note: {}", a.channels[ci].messages.last().unwrap().text);
        assert!(a.channels[ci].round.is_empty());
        assert_eq!(a.leading_mentions(ci, &text), Ok(Some(vec![first])));
    }

    #[test]
    fn a_room_waiting_on_a_paused_agent_says_so_once_with_what_to_do() {
        let (mut a, ci, q, _) = app_with_room();
        let handle = a.agents[0].handle.trim_start_matches('@').to_string();
        a.send_to_room(ci, &format!("@{handle} hello")).unwrap();
        let i = a.agents.iter().position(|x| x.id == q).unwrap();
        a.agents[i].queue_paused = true;
        let before = a.channels[ci].messages.len();
        a.tick_rooms();
        a.tick_rooms();
        let notes: Vec<&String> = a.channels[ci].messages[before..].iter().map(|m| &m.text).collect();
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("is paused") && notes[0].contains("Resume") && notes[0].contains("Stop"));
    }

    #[test]
    fn an_at_mention_picks_who_answers_and_limits_hold() {
        let (mut a, ci, owner, other) = app_with_room();
        let name = a.agent_by_id(other).unwrap().name.clone();
        assert_eq!(a.room_answerer(ci, &format!("@{name} can you check?")), Some(other));
        assert_eq!(a.room_answerer(ci, "anyone?"), Some(owner));
        a.channels[ci].everyone = false;
        a.send_to_room(ci, "one").unwrap();
        a.send_to_room(ci, "two").unwrap();
        assert!(a.send_to_room(ci, "three").unwrap_err().contains("Two messages"));
        assert_eq!(a.stop_room(ci), 2);
        assert!(a.agents.iter().all(|x| x.queue.is_empty()));
        assert!(a.send_to_room(ci, "again").is_ok());
        a.channels[ci].archived = true;
        assert!(a.send_to_room(ci, "x").is_err());
    }

    fn answer(a: &mut App, qid: u64, text: &str, error: Option<&str>) {
        if error.is_none() {
            a.flow_job_text(qid, text, true);
        }
        a.flow_job_end(qid, error.map(str::to_string));
        a.tick_rooms();
    }

    #[test]
    fn in_an_open_room_everyone_answers_in_turn_and_reads_the_others_first() {
        let (mut a, ci, owner, other) = app_with_room();
        assert!(a.channels[ci].everyone, "new rooms are open: everyone answers");
        assert_eq!(a.room_answerers(ci, "Introduce yourselves"), vec![owner, other]);
        let name = a.agent_by_id(other).unwrap().name.clone();
        assert_eq!(a.room_answerers(ci, &format!("@{name} just you")), vec![other]);

        a.send_to_room(ci, "Introduce yourselves").unwrap();
        // only the first is asked; the next waits for its turn
        assert_eq!(a.room_jobs.len(), 1);
        assert!(a.send_to_room(ci, "and another").unwrap_err().contains("still answering"));
        let (q1, (_, who1)) = a.room_jobs.iter().map(|(q, v)| (*q, *v)).next().unwrap();
        assert_eq!(who1, owner);
        // the first one fails (say its folder is missing): the round goes on
        answer(&mut a, q1, "", Some("no folder"));
        let (q2, (_, who2)) = a.room_jobs.iter().map(|(q, v)| (*q, *v)).next().unwrap();
        assert_eq!(who2, other);
        let i = a.agents.iter().position(|x| x.id == other).unwrap();
        let prompt = a.agents[i].prompts.get(&q2).unwrap().clone();
        assert!(prompt.contains("one after another") && prompt.contains("Introduce yourselves"));
        assert_eq!(a.channels[ci].author_queue, 1, "still answering");
        answer(&mut a, q2, "Hi, I write the copy.", None);
        assert_eq!(a.channels[ci].messages.last().unwrap().text, "Hi, I write the copy.");
        assert_eq!(a.channels[ci].author_queue, 0);
        assert!(a.room_jobs.is_empty() && a.channels[ci].round.is_empty());

        // the next answer reads the earlier ones
        a.send_to_room(ci, "Ideas for YouTube?").unwrap();
        let (q3, _) = a.room_jobs.iter().map(|(q, v)| (*q, *v)).next().unwrap();
        answer(&mut a, q3, "Shorts from our best sellers.", None);
        let (q4, _) = a.room_jobs.iter().map(|(q, v)| (*q, *v)).next().unwrap();
        let p4 = a.agents[i].prompts.get(&q4).unwrap().clone();
        assert!(p4.contains("Shorts from our best sellers."));
        // Stop drops the waiting turns too
        assert!(a.stop_room(ci) >= 1);
        assert!(a.room_jobs.is_empty() && a.channels[ci].round.is_empty());
        assert!(a.send_to_room(ci, "again").is_ok());
    }

    #[test]
    fn a_room_keeps_its_mission_and_its_details_can_be_changed() {
        let (mut a, ci, owner, other) = app_with_room();
        a.open_edit_room(ci);
        let f = a.room_form.as_mut().unwrap();
        assert_eq!((f.name.as_str(), f.members.clone()), ("build", vec![owner, other]));
        f.name = "# The Gambits".into();
        f.topic = "ideas".into();
        f.mission = "  Grow the shop.  ".into();
        f.members = vec![other, owner];
        f.owner_only = true;
        assert_eq!(a.save_room_form(), Ok(ci));
        assert!(a.room_form.is_none());
        let c = &a.channels[ci];
        assert_eq!((c.name.as_str(), c.topic.as_str(), c.mission.as_str()), ("# The Gambits", "ideas", "Grow the shop."));
        assert_eq!(c.owner, Some(other), "the first member answers first");
        assert!(!c.everyone);
        // every answer is written with the mission in front of it
        a.channels[ci].everyone = true;
        a.send_to_room(ci, "Ideas?").unwrap();
        let (qid, (_, who)) = a.room_jobs.iter().map(|(q, v)| (*q, *v)).next().unwrap();
        let i = a.agents.iter().position(|x| x.id == who).unwrap();
        assert!(a.agents[i].prompts.get(&qid).unwrap().contains("mission, which every answer serves:\nGrow the shop."));
        // a new room from the sheet, and the checks
        a.open_new_room();
        assert_eq!(a.save_room_form(), Err("Give the room a name.".into()));
        let f = a.room_form.as_mut().unwrap();
        f.name = "launch".into();
        assert_eq!(a.save_room_form(), Err("Add at least one agent.".into()));
        a.room_form.as_mut().unwrap().members = vec![owner];
        a.room_form.as_mut().unwrap().mission = "Ship it".into();
        let ni = a.save_room_form().unwrap();
        assert_eq!(a.channels[ni].mission, "Ship it");
        assert!(a.channels[ni].everyone);
    }

    #[test]
    fn room_talk_stays_in_the_room_and_old_copies_are_taken_out() {
        let (mut a, ci, owner, _) = app_with_room();
        a.channels[ci].everyone = false;
        let i = a.agents.iter().position(|x| x.id == owner).unwrap();
        let before = a.agents[i].messages.len();
        a.send_to_room(ci, "Hello room").unwrap();
        assert_eq!(a.agents[i].messages.len(), before, "the room's prompt is not in the agent's chat");
        // an old save: the prompt and the reply were copied into the chat
        let reply = "We ship on Friday.";
        a.channels[ci].messages.push(Message { id: 9001, speaker: Speaker::Peer, who: a.agents[i].name.clone(), text: reply.into(), kind: MsgKind::Text, time: "1".into(), delivered: true, attachments: vec![] });
        let mine = Message { id: 9002, speaker: Speaker::Me, who: "You".into(), text: "And just between us?".into(), kind: MsgKind::Text, time: "1".into(), delivered: true, attachments: vec![] };
        a.agents[i].messages.push(Message { id: 9003, speaker: Speaker::Peer, who: "Room \u{00b7} # build".into(), text: "You are...".into(), kind: MsgKind::Text, time: "1".into(), delivered: true, attachments: vec![] });
        a.agents[i].messages.push(Message { id: 9004, speaker: Speaker::Agent, who: String::new(), text: reply.into(), kind: MsgKind::Text, time: "1".into(), delivered: true, attachments: vec![] });
        a.agents[i].messages.push(mine);
        assert_eq!(a.room_talk_in_chats(), 2);
        assert_eq!(a.split_room_talk(), 2);
        let ids: Vec<u64> = a.agents[i].messages.iter().map(|m| m.id).collect();
        assert!(ids.contains(&9002) && !ids.contains(&9003) && !ids.contains(&9004), "your own chat is kept");
        assert_eq!(a.room_talk_in_chats(), 0);
    }

    #[test]
    fn a_room_needs_a_name_and_an_agent_and_errors_are_posted() {
        let (mut a, ci, owner, _) = app_with_room();
        assert!(a.new_room(" ", "", vec![owner]).is_err());
        assert!(a.new_room("x", "", vec![]).is_err());
        a.send_to_room(ci, "hi").unwrap();
        let qid = *a.room_jobs.keys().next().unwrap();
        a.flow_job_end(qid, Some("Not signed in".into()));
        a.tick_rooms();
        assert!(a.channels[ci].messages.last().unwrap().text.contains("Not signed in"));
    }
}
