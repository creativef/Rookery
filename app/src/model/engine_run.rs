//! Real engine runs: start the next job, feed the run's events into the
//! chat, and answer approvals.

use crate::providers::Provider;

use super::*;

impl App {
    // ------------------------------------------------------------ real engines

    /// Start, feed and finish real engine runs. Called every frame; never
    /// blocks, since the engines run on their own threads.
    pub fn poll_engines(&mut self) {
        for i in 0..self.agents.len() {
            if !self.agents[i].provider.is_real() {
                continue;
            }
            let agent_id = self.agents[i].id;
            if self.runs.contains_key(&agent_id) {
                self.feed_run(i);
            } else {
                self.start_next_run(i);
            }
        }
        self.activity.tick(crate::activity::now());
    }

    /// The person answered an approval card. For a real engine, Allow queues
    /// a follow-up run with exactly that action permitted, once.
    pub fn answer_approval(&mut self, idx: usize, msg_id: u64, allow: bool) {
        let Some(a) = self.agents.get_mut(idx) else {
            return;
        };
        let Some(MsgPart::Approval(ap)) = a.parts.get_mut(&msg_id) else {
            return;
        };
        if ap.state != ApprovalState::Pending {
            return;
        }
        ap.state = if allow {
            ApprovalState::Allowed
        } else {
            ApprovalState::Denied
        };
        let (action, detail, grant) = (ap.action.clone(), ap.detail.clone(), ap.grant.clone());
        if !allow {
            self.say("Declined");
            return;
        }
        if !a.provider.is_real() || grant.is_empty() {
            self.say("Approved");
            return;
        }
        a.grants.push(grant);
        self.seed_counter += 1;
        let qid = self.seed_counter;
        let time = self.now_label();
        let a = &mut self.agents[idx];
        a.prompts.insert(
            qid,
            format!("You are now allowed to do this, once: {action} ({detail}). Carry on with the task."),
        );
        a.queue.push(QueueItem {
            id: qid,
            text: format!("Allowed: {}", shorten(&action, 60)),
            state: QueueState::Waiting,
            added: time, ..Default::default()
        });
        if a.session != SessionState::Working {
            a.session = SessionState::Working;
        }
        self.say("Allowed once. The agent carries on.");
    }

    pub fn engines_busy(&self) -> bool {
        !self.runs.is_empty() || self.tool_tries.off.looking() || !self.auth_checks.is_empty() || self.login.is_some() || !self.addon_jobs.is_empty()
    }

}

impl App {
    pub(crate) fn start_next_run(&mut self, i: usize) {
        {
            let a = &self.agents[i];
            if a.session != SessionState::Working || a.queue_paused {
                return;
            }
        }
        // A job stopped by a usage limit waits for its reset.
        if self.limit_gate(i) {
            return;
        }
        // The daily limit: every job (yours, a routine's, a workflow step,
        // a room's, another agent's) starts here, so one gate holds them all.
        if self.agents[i].queue.iter().any(|q| q.state != QueueState::Done) && !self.cap_gate(i) {
            return;
        }
        // Shared folders: wait for whoever is working there, in turn.
        if self.turn_wait(i).is_some() {
            return;
        }
        self.forget_places();
        let agent_id = self.agents[i].id;
        {
            // Pick the job first: whether it's a room's decides the browser.
            let a = &mut self.agents[i];
            if !a.queue.iter().any(|q| q.state == QueueState::Running) {
                match a.queue.iter_mut().find(|q| q.state == QueueState::Waiting) {
                    Some(next) => next.state = QueueState::Running,
                    None => {
                        a.session = SessionState::Ready;
                        // the last job is done: back on its own engine
                        self.back_home(i);
                        return;
                    }
                }
            }
        }
        // a new job starts on the agent's own model (or a backup, after a limit)
        if let Some(qid) = self.agents[i].queue.iter().find(|q| q.state == QueueState::Running).map(|q| q.id) {
            self.backup_for_job(i, qid);
            // where the person said no to commands, an engine starts only when
            // Rookery has seen that it can't run any
            match self.held_to_no(i, qid) {
                Some(Ok(())) => {}
                Some(Err(why)) => {
                    self.runs.insert(agent_id, (crate::engines::Run::refused(crate::engines::commands_off::refusal(self.agents[i].provider, &why)), 0));
                    return;
                }
                None => {
                    if let Some(q) = self.agents[i].queue.iter_mut().find(|q| q.id == qid) {
                        q.state = QueueState::Waiting;
                    }
                    return;
                }
            }
        }
        let bridge = if self.agents[i].provider.is_real() { self.tool_bridge(agent_id) } else { None };
        let brief = self.brief(agent_id, bridge.is_some());
        let budget = self.agents[i].queue.iter().find(|q| q.state == QueueState::Running).and_then(|q| self.job_budgets.get(&q.id).copied());
        // what the person taught this agent that fits the job, in the message
        // (not the brief, so the cached prefix holds)
        let lessons = match self.agents[i].queue.iter().find(|q| q.state == QueueState::Running).map(|q| (q.id, q.text.clone())) {
            Some((qid, short)) if self.agents[i].provider.is_real() => {
                let task = self.agents[i].prompts.get(&qid).cloned().unwrap_or(short);
                let room = self.room_jobs.get(&qid).map(|(cid, _)| *cid);
                self.lessons_for_job(agent_id, qid, room, &task)
            }
            _ => String::new(),
        };
        // the brand voice, for writing work only, in the message too
        let voice = match self.agents[i].queue.iter().find(|q| q.state == QueueState::Running).map(|q| q.id) {
            Some(qid) => {
                let task = self.agents[i].prompts.get(&qid).cloned().unwrap_or_default();
                self.voice_note_for_job(i, qid, &task)
            }
            None => String::new(),
        };
        let a = &mut self.agents[i];
        let Some(item) = a.queue.iter().find(|q| q.state == QueueState::Running) else {
            return;
        };
        let mut prompt = a.prompts.get(&item.id).cloned().unwrap_or_else(|| item.text.clone());
        if !voice.is_empty() {
            prompt = format!("{prompt}\n\n{voice}");
        }
        // Skills that look like a fit, matched on this machine (no model
        // call). In the message, not the brief, so the cached prefix holds.
        if bridge.is_some() {
            if let Some(hint) = crate::skillfind::suggestion(&item.text) {
                prompt = format!("{hint}\n\n{prompt}");
            }
        }
        if !lessons.is_empty() {
            prompt = format!("{lessons}\n{prompt}");
        }
        // A room's work runs in that room's own conversation with the engine,
        // and a project's in the project's.
        let for_project = self.projects.run_for(item.id);
        let room = self.room_jobs.get(&item.id).map(|(cid, _)| *cid).or(for_project.as_ref().map(|p| p.id));
        let session_owned: Option<String> = match room {
            Some(cid) => a.room_sessions.get(&cid).cloned(),
            None => a.engine_session.clone(),
        };
        let off = for_project.as_ref().is_some_and(|p| p.no_commands);
        if off {
            prompt = format!("{}\n\n{prompt}", crate::project_read::how(a.provider == Provider::Codex, for_project.as_ref().is_some_and(|p| p.reads_only)));
        }
        // a conversation the engine doesn't have: Rookery's text of it goes along
        if room.is_none() && session_owned.is_none() && a.retell {
            prompt = format!("{}{prompt}", crate::convos::retold(a, item.id));
        }
        if a.provider == Provider::Codex {
            // Codex has no system-prompt flag: the brief goes in front of the
            // first message of a conversation, and again whenever it changes.
            if session_owned.is_none() || a.brief_sent != brief {
                prompt = format!("{brief}\n---\n\n{prompt}");
                a.brief_sent = brief.clone();
            }
        }
        if !cfg!(test) {
            if let Ok(home) = std::env::var("HOME") {
                crate::engines::make_default_folder(&a.workspace, std::path::Path::new(&home));
            }
        }
        // a project's work happens in the project's folder, as freely as the
        // person allowed there, not in the agent's own
        let cwd = match &for_project {
            Some(p) => p.folder.clone(),
            None => crate::engines::expand_home(&a.workspace),
        };
        // An agent made from a prompt gets ~/work/<name>, which nothing had
        // made yet: make it (only there, Rookery's own folder for agents).
        crate::engines::make_agent_folder(&cwd);
        let grants = match &for_project {
            Some(p) => p.grants.clone(),
            None => std::mem::take(&mut a.grants),
        };
        let permission = for_project.as_ref().map_or(a.permission, |p| p.permission);
        let proof = for_project.is_some();
        let session = session_owned.as_deref();
        let (spec, parser): (crate::engines::RunSpec, Box<dyn crate::engines::LineParser>) =
            match a.provider {
                Provider::Claude => {
                    let mut spec = crate::engines::claude::spec(&prompt, permission, session, &grants, cwd);
                    if let Some(m) = chosen_model(Provider::Claude, &a.model) {
                        spec.args.push("--model".into());
                        spec.args.push(m);
                    }
                    if let Some(b) = budget {
                        spec.args.extend(crate::engines::claude::budget_args(b));
                    }
                    (spec, Box::new(crate::engines::claude::Parser::new().recording(proof)))
                }
                Provider::Codex => {
                    let mut spec = crate::engines::codex::spec(&prompt, permission, session, &grants, cwd);
                    // Its temp folder (TMPDIR), inside its own folder.
                    let _ = std::fs::create_dir_all(spec.cwd.join(".rookery-tmp"));
                    if let Some(m) = chosen_model(Provider::Codex, &a.model) {
                        // right after `exec`, before `resume`
                        spec.args.insert(1, "-m".into());
                        spec.args.insert(2, m);
                    }
                    let can_write = permission != Permission::Ask || grants.iter().any(|g| g == crate::engines::codex::GRANT_WRITE);
                    (spec, Box::new(crate::engines::codex::Parser::for_run(can_write).recording(proof)))
                }
                Provider::Custom => {
                    let found = self.custom_providers.iter().find(|c| c.id == a.endpoint).map(|c| (c.name.clone(), c.base_url.clone(), c.token()));
                    let problem = match &found {
                        None => Some("The provider this agent used was removed. Pick another in Edit agent, then resume.".to_string()),
                        Some((name, _, None)) => Some(format!("{name} has no API key on this Mac. Add it in Settings, under Providers, then resume.")),
                        Some(_) if a.model.trim().is_empty() => Some("Pick a model for this agent (click the model in its header), then resume.".to_string()),
                        _ => None,
                    };
                    if let Some(why) = problem {
                        if let Some(q) = a.queue.iter_mut().find(|q| q.state == QueueState::Running) {
                            q.state = QueueState::Waiting;
                        }
                        a.session = SessionState::Paused;
                        if for_project.is_none() {
                            a.grants = grants;
                        }
                        self.push_engine_message(i, Speaker::System, MsgKind::Note, why);
                        return;
                    }
                    let (name, base, token) = found.unwrap();
                    let mut spec = crate::engines::claude::spec(&prompt, permission, session, &grants, cwd);
                    spec.env = crate::engines::keys::anthropic_env(&base, &token.unwrap_or_default(), &a.model);
                    spec.display = format!("{name} (through Claude Code)");
                    (spec, Box::new(crate::engines::claude::Parser::new().recording(proof)))
                }
                Provider::OpenRouter | Provider::DeepSeek => {
                    let Some(kp) = a.provider.key_provider() else { return };
                    let loaded = crate::engines::keys::load_checked(kp);
                    let Ok(Some(key)) = loaded else {
                        // No key, or macOS wouldn't hand it over: a backup
                        // model takes the job, or it waits, saying how to fix it.
                        if for_project.is_none() {
                            a.grants = grants;
                        }
                        let qid = a.queue.iter().find(|q| q.state == QueueState::Running).map(|q| q.id).unwrap_or(0);
                        let room = self.quiet_room(qid);
                        let why = match &loaded {
                            Err(e) => format!("macOS didn't let Rookery read the {} key from the Keychain ({e}).", kp.display()),
                            _ => format!("{} has no API key on this Mac.", kp.display()),
                        };
                        if qid != 0 && self.try_backup(i, qid, room, &why) {
                            return self.start_next_run(i);
                        }
                        let a = &mut self.agents[i];
                        if let Some(q) = a.queue.iter_mut().find(|q| q.state == QueueState::Running) {
                            q.state = QueueState::Waiting;
                        }
                        a.session = SessionState::Paused;
                        self.push_engine_message(
                            i,
                            Speaker::System,
                            MsgKind::Note,
                            match &loaded {
                                Err(e) => keychain_note(kp.display(), e),
                                _ => format!("{} has no API key on this Mac yet. Add one in Settings, under Providers, then resume.", kp.display()),
                            },
                        );
                        return;
                    };
                    let mut spec = crate::engines::claude::spec(&prompt, permission, session, &grants, cwd);
                    // Batch-only variants (`...:batch`) were listed for a while and the
                    // chat endpoint refuses them: run the same model's chat version.
                    let model = a.model.trim().strip_suffix(":batch").unwrap_or(a.model.trim()).to_string();
                    spec.env = crate::engines::keys::gateway_env(kp, &key, &model);
                    spec.display = format!("{} (through Claude Code)", kp.display());
                    (spec, Box::new(crate::engines::claude::Parser::new().recording(proof)))
                }
                _ => return,
            };
        let mut spec = spec;
        if off {
            // Codex reads files through the bridge then
            let ready = if bridge.is_none() && a.provider == Provider::Codex { Err("Its way of reading files couldn't be opened.".to_string()) } else { crate::engines::commands_off::close(&mut spec, a.provider) };
            if let Err(why) = ready {
                self.runs.insert(agent_id, (crate::engines::Run::refused(crate::engines::commands_off::refusal(a.provider, &why)), 0));
                return;
            }
        }
        if let Some(p) = crate::engines::commands_off::Engine::of(a.provider).and_then(|e| self.tool_tries.off.program.get(&e)) {
            spec.program = p.clone();
        }
        if let Some(p) = &for_project {
            crate::projects::reach(&mut spec, a.provider == Provider::Codex, &p.dirs);
        }
        if a.provider == Provider::Codex {
            if let Some(b) = &bridge {
                crate::engines::codex::add_bridge(&mut spec, b);
            }
        } else {
            if let Some(b) = &bridge {
                crate::engines::claude::add_bridge(&mut spec, b);
            }
            crate::engines::claude::add_brief(&mut spec, &brief);
        }
        // a safety copy of the folder first, so the run can be undone
        let mut run_id = a.queue.iter().find(|q| q.state == QueueState::Running).map(|q| q.id).unwrap_or(0);
        if crate::changes::load(a.id, run_id).is_some() {
            // the job ran before and changed files (then waited): this part
            // gets a copy of its own, so the first part can still be undone
            self.seed_counter += 1;
            run_id = self.seed_counter;
        }
        let no_copy = crate::changes::begin(a.id, run_id, &spec.cwd.clone(), self.snapshot_keep);
        let a = &mut self.agents[i];
        let run = crate::engines::start(spec, parser);
        a.last_active = crate::mail::now_secs();
        let now = a.last_active;
        if let Some(q) = a.queue.iter_mut().find(|q| q.state == QueueState::Running) {
            q.started = now;
        }
        let started = a.id;
        self.runs.insert(started, (run, 0));
        self.stuck_watch.insert(started, crate::stuck::Watch::new(crate::mail::now_secs()));
        // the room starts the run at plain work until the engine says more
        self.activity.clear(started);
        self.activity.note(started, crate::activity::Doing::Work, crate::activity::now());
        if let Some(why) = no_copy {
            if room.is_none() {
                self.push_engine_message(i, Speaker::System, MsgKind::Note, why);
            }
        }
        // Memory changes left from a run that was stopped are dropped.
        self.memory_pending.remove(&started);
    }

    /// One Codex turn's own use, from the conversation's running total.
    pub(crate) fn codex_turn(&mut self, i: usize, room: Option<u64>, total: crate::engines::Spend) -> crate::engines::Spend {
        let a = &mut self.agents[i];
        let key = match room {
            Some(cid) => a.room_sessions.get(&cid).cloned(),
            None => a.engine_session.clone(),
        }
        .unwrap_or_default();
        let before = a.codex_totals.get(&key).copied().unwrap_or([0; 3]);
        let now = [total.input, total.cached, total.output];
        // a total smaller than before means a new count began: take it whole
        let shrank = now.iter().zip(before.iter()).any(|(n, b)| n < b);
        let turn = if shrank { now } else { [now[0] - before[0], now[1] - before[1], now[2] - before[2]] };
        a.codex_totals.insert(key, now);
        let used = turn[0] + turn[1] + turn[2];
        if used > 0 {
            let w = a.window();
            a.context_used = (used.min(u32::MAX as u64) as u32).min(w);
        }
        crate::engines::Spend { input: turn[0], cached: turn[1], output: turn[2], ..total }
    }

    /// Jobs an agent finished that have a recorded cost: the stand-in for
    /// its shelf when the saved file has no count of its own.
    pub fn jobs_with_cost(costs: &[crate::spend::JobCost], agent_id: u64) -> u32 {
        let mut jobs: Vec<u64> = costs.iter().filter(|c| c.agent_id == agent_id).map(|c| c.job).collect();
        jobs.sort_unstable();
        jobs.dedup();
        jobs.len() as u32
    }

    /// How many finished jobs an agent's room shows on its shelf.
    pub fn jobs_done_of(&self, i: usize) -> u32 {
        let a = &self.agents[i];
        a.jobs_done.unwrap_or_else(|| Self::jobs_with_cost(&self.job_costs, a.id))
    }

    fn feed_run(&mut self, i: usize) {
        use crate::engines::EngineEvent as E;
        let agent_id = self.agents[i].id;
        let events = match self.runs.get_mut(&agent_id) {
            Some((run, _)) => run.drain(),
            None => return,
        };
        let mut ended = false;
        let mut end_error: Option<String> = None;
        // the queue item this run serves, so a workflow waiting on it hears the reply
        let qid = self.agents[i].queue.iter().find(|q| q.state == QueueState::Running).map(|q| q.id).unwrap_or(0);
        // Room work stays in the room: its answer goes there, not into this
        // agent's own chat (only an approval card shows here, since that is
        // where you press Allow).
        let room = self.quiet_room(qid);
        let project = self.projects.of_job(qid).is_some();
        let now = crate::mail::now_secs();
        for ev in events {
            if let Some(w) = self.stuck_watch.get_mut(&agent_id) {
                match &ev {
                    E::Tool { name, detail } if name != crate::engines::USED_SKILL => w.action(name, detail, now),
                    E::ToolResult { failed, text } => w.result(*failed, text, now),
                    E::Text(_) | E::NeedsApproval { .. } | E::Usage(_) => w.alive(now),
                    _ => {}
                }
            }
            // what the room shows: the engine's own tool and text events
            match &ev {
                E::Tool { name, .. } => self.activity.note(agent_id, crate::activity::of_tool(name), crate::activity::now()),
                E::Text(t) if !t.trim().is_empty() => self.activity.note(agent_id, crate::activity::Doing::Speak, crate::activity::now()),
                _ => {}
            }
            if let E::Tool { name, detail } = &ev {
                if name == crate::engines::USED_SKILL && !detail.is_empty() {
                    self.run_skills.entry(agent_id).or_default().push(detail.clone());
                }
            }
            match ev {
                E::Spend(s) => {
                    let s = if self.agents[i].provider == Provider::Codex { self.codex_turn(i, room, s) } else { s };
                    let skills = self.run_skills.remove(&agent_id).unwrap_or_default();
                    let cost = self.record_spend(i, &s, &skills);
                    self.note_job_cost(qid, agent_id, room, &s, cost);
                    self.after_spend(i);
                }
                E::Session(id) => match room {
                    Some(cid) => {
                        self.agents[i].room_sessions.insert(cid, id);
                    }
                    None => {
                        let a = &mut self.agents[i];
                        a.engine_session = Some(id);
                        if a.on_backup.is_none() {
                            a.retell = false;
                        }
                    }
                },
                E::Text(t) if room.is_some() => {
                    // 0: no bubble yet (or a tool call ended it), 1: inside one
                    let new = self.runs.get(&agent_id).map(|r| r.1 == 0).unwrap_or(true);
                    self.flow_job_text(qid, &t, new);
                    if let Some(r) = self.runs.get_mut(&agent_id) {
                        r.1 = 1;
                    }
                }
                E::Tool { name, detail } if room.is_some() => {
                    if let Some(r) = self.runs.get_mut(&agent_id) {
                        r.1 = 0;
                    }
                    // the room sees which skill an agent reached for
                    if name == crate::engines::USED_SKILL && !detail.is_empty() {
                        let cid = room.unwrap_or_default();
                        if let Some(ci) = self.channels.iter().position(|c| c.id == cid) {
                            let who = self.agents[i].name.clone();
                            self.room_note(ci, format!("{who} is using the {detail} skill."));
                        }
                    }
                }
                E::Text(t) => {
                    let reply = self.runs.get(&agent_id).map(|r| r.1).unwrap_or(0);
                    let pos = self.agents[i].messages.iter().position(|m| m.id == reply && reply != 0);
                    self.flow_job_text(qid, &t, pos.is_none());
                    match pos {
                        Some(p) => self.agents[i].messages[p].text.push_str(&t),
                        None => {
                            let id = self.push_engine_message(i, Speaker::Agent, MsgKind::Text, t);
                            if let Some(r) = self.runs.get_mut(&agent_id) {
                                r.1 = id;
                            }
                        }
                    }
                }
                E::Tool { name, detail } => {
                    let id = self.push_engine_message(i, Speaker::Agent, MsgKind::ToolCall, format!("{name} {detail}"));
                    self.agents[i].parts.insert(
                        id,
                        MsgPart::Tool(ToolCall { label: name, detail, ok: true, ms: 0 }),
                    );
                    // Text after a tool call starts a new bubble.
                    if let Some(r) = self.runs.get_mut(&agent_id) {
                        r.1 = 0;
                    }
                }
                E::Did { id, what, detail } => self.projects.did(qid, id, what, detail),
                E::Got { id, failed, text } => self.projects.got(qid, &id, failed, text),
                // a project asks for it on its own page
                E::NeedsApproval { action, detail, grant } if project => {
                    self.flow_job_approval(qid);
                    self.projects.asked(qid, action, detail, grant);
                }
                E::NeedsApproval {
                    action,
                    detail,
                    grant,
                } => {
                    self.flow_job_approval(qid);
                    let note = if grant.is_empty() {
                        format!("{action}: {detail}\n\nThis can't be allowed one-off. Change the agent's permission if you trust it.")
                    } else {
                        format!("{action}: {detail}")
                    };
                    if !grant.is_empty() {
                        let title = format!("{} needs your OK", self.agents[i].name);
                        self.notice(crate::notify::Kind::Approval, Some(i), title, &format!("{action}: {detail}"));
                    }
                    let id = self.push_engine_message(i, Speaker::Agent, MsgKind::Approval, note);
                    self.agents[i].parts.insert(
                        id,
                        MsgPart::Approval(Approval {
                            action,
                            detail,
                            state: if grant.is_empty() {
                                ApprovalState::Denied
                            } else {
                                ApprovalState::Pending
                            },
                            grant,
                        }),
                    );
                    if let Some(r) = self.runs.get_mut(&agent_id) {
                        r.1 = 0;
                    }
                }
                E::Denied(why) => {
                    if room.is_none() {
                        self.push_engine_message(i, Speaker::System, MsgKind::Note, why);
                    }
                }
                // Codex's number is the conversation's running total: the
                // context is set from this turn's own share, in codex_turn.
                E::Usage(_) if self.agents[i].provider == Provider::Codex => {}
                E::Usage(n) => {
                    let w = self.agents[i].window();
                    self.agents[i].context_used = n.min(w);
                }
                E::ToolResult { .. } => {}
                E::LimitResets(at) => self.note_reset(qid, at),
                E::Done => ended = true,
                E::Error(why) => {
                    // said below, unless a backup model takes the job instead
                    end_error = Some(why);
                    ended = true;
                }
            }
        }
        if ended {
            self.stuck_watch.remove(&agent_id);
        } else if self.stuck.on && qid != 0 {
            // going nowhere? Waiting on the person never counts.
            // only cards from this job: an old card left open elsewhere in
            // the chat doesn't make this run "waiting"
            let waiting = self.agents[i].messages.iter().rev().take_while(|m| m.id > qid).any(|m| self.need_of_msg(i, m));
            let why = self.stuck_watch.get(&agent_id).and_then(|w| w.check(now, waiting, self.stuck.sense));
            if let Some(why) = why {
                if project {
                    // the project decides what happens next, not the agent's chat
                    let said = why.say();
                    self.stop_job(agent_id, qid);
                    self.flow_jobs.insert(qid, crate::flow::JobOut { done: true, error: Some(format!("{}{said}", crate::projects::CIRCLES)), ..Default::default() });
                    return;
                }
                self.stuck_pause(i, qid, room, why);
                return;
            }
        }
        if ended {
            if let Some(why) = end_error.clone() {
                if let Some(at) = crate::nightshift::reset_at(&why, now) {
                    self.note_reset(qid, at);
                }
                if self.engine_forgot(i, qid, room, &why) || self.try_backup(i, qid, room, &why) || self.wait_for_limit(i, qid, room, &why) {
                    // this run is over; the job waits for the backup model, for
                    // the limit to reset, or to start its conversation again
                    self.drop_memory(agent_id);
                    self.changes_so_far(agent_id, room, qid);
                    self.runs.remove(&agent_id);
                    self.run_skills.remove(&agent_id);
                    return;
                }
                if room.is_none() {
                    self.push_engine_message(i, Speaker::System, MsgKind::Note, why);
                }
            }
            self.limit_resets.remove(&qid);
            let name = self.agents[i].name.clone();
            match &end_error {
                Some(_) if room.is_some() => {}
                Some(why) => self.notice(crate::notify::Kind::Failed, Some(i), format!("{name} stopped"), why),
                None if self.room_jobs.contains_key(&qid) || self.mail_jobs.contains_key(&qid) || self.comment_jobs.contains_key(&qid) => {}
                None => {
                    let last = self.agents[i].messages.iter().rev().find(|m| m.speaker == Speaker::Agent && m.kind == MsgKind::Text).map(|m| m.text.clone()).unwrap_or_else(|| "Finished.".into());
                    self.notice(crate::notify::Kind::Finished, Some(i), format!("{name} finished"), &last);
                }
            }
            // What the agent changed in memory is kept only when the run ended well.
            if end_error.is_none() {
                self.commit_memory(agent_id);
                let workflow = self.flow_jobs.contains_key(&qid) && !self.mail_jobs.contains_key(&qid);
                if room.is_none() && !workflow {
                    self.count_turn_for_review(agent_id);
                }
            } else {
                self.drop_memory(agent_id);
            }
            // the answer's first bubble takes the job's own id
            let answer = self.agents[i].messages.iter().rev().take_while(|m| m.id >= qid).find(|m| m.speaker == Speaker::Agent && m.kind == MsgKind::Text).map(|m| m.text.clone());
            let answer_id = self.agents[i].messages.iter().rev().take_while(|m| m.id >= qid).find(|m| m.speaker == Speaker::Agent && m.kind == MsgKind::Text).map(|m| m.id);
            if let Some(item) = self.agents[i].queue.iter_mut().find(|q| q.state == QueueState::Running) {
                item.ended = crate::mail::now_secs();
                item.error = end_error.clone();
                item.answer = answer.as_deref().map(|t| crate::model::shorten(t, 240)).unwrap_or_default();
            }
            self.voice_job_end(qid, end_error.as_deref(), answer.as_deref());
            self.note_job_end(qid, end_error.clone(), answer);
            let failed = end_error.is_some();
            self.flow_job_end(qid, end_error);
            // what it cost goes with the answer: in the chat, or the room's newest from this agent
            let answer_id = match room.and_then(|cid| self.channels.iter().find(|c| c.id == cid)) {
                Some(c) => {
                    let who = &self.agents[i].name;
                    c.messages.iter().rev().take_while(|m| m.id >= qid).find(|m| &m.who == who && matches!(m.speaker, Speaker::Peer | Speaker::Agent) && m.kind == MsgKind::Text).map(|m| m.id)
                }
                None => answer_id,
            };
            self.tie_job_cost(qid, agent_id, answer_id);
            self.lessons_answered(qid, if failed { None } else { answer_id });
            // under the answer: what the run changed, with Undo
            self.changes_done(agent_id, room);
            self.runs.remove(&agent_id);
            self.run_skills.remove(&agent_id);
            // an older file's count, from costs, not counting this job's own
            let this_one = self.job_costs.iter().any(|c| c.agent_id == agent_id && c.job == qid) as u32;
            let seed = Self::jobs_with_cost(&self.job_costs, agent_id) - this_one;
            let a = &mut self.agents[i];
            if let Some(item) = a.queue.iter_mut().find(|q| q.state == QueueState::Running) {
                item.state = QueueState::Done;
                let qid = item.id;
                a.prompts.remove(&qid);
            }
            a.turns += 1;
            a.last_active = crate::mail::now_secs();
            // the room's shelf and its short moment: real outcomes only
            if !failed {
                let had = a.jobs_done.unwrap_or(seed);
                a.jobs_done = Some(had + 1);
            }
            self.activity.clear(agent_id);
            self.activity.finished(agent_id, if failed { crate::activity::Moment::Failed } else { crate::activity::Moment::Done }, crate::activity::now());
            if self.selected != i && room.is_none() {
                self.agents[i].unread += 1;
            }
            self.back_home(i);
        }
    }

    /// The room or project a job belongs to: its words stay there, out of the
    /// agent's own chat.
    pub fn quiet_room(&self, qid: u64) -> Option<u64> {
        self.room_jobs.get(&qid).map(|(cid, _)| *cid).or_else(|| self.projects.of_job(qid))
    }

    pub(crate) fn push_engine_message(&mut self, i: usize, speaker: Speaker, kind: MsgKind, text: String) -> u64 {
        self.seed_counter += 1;
        let id = self.seed_counter;
        let time = self.now_label();
        let who = match speaker {
            Speaker::System => self.app_name.clone(),
            _ => self.agents[i].name.clone(),
        };
        self.agents[i].messages.push(Message {
            id,
            speaker,
            who,
            text,
            kind,
            time,
            delivered: true,
            attachments: Vec::new(),
        });
        id
    }

}

/// What the agent's chat says when macOS won't hand over a saved key. After
/// a rebuild macOS asks again; a refused or mistyped password comes back as
/// an error, and the person needs to know what to press, not what it said.
pub(crate) fn keychain_note(provider: &str, err: &str) -> String {
    let e = err.to_lowercase();
    if e.contains("passphrase") || e.contains("not correct") || e.contains("denied") || e.contains("not allowed") || e.contains("interaction") || e.contains("authoriz") {
        format!("macOS needs your OK to use the saved {provider} key. Press Resume and choose Always Allow, or paste the key again in Settings > Providers > API keys.")
    } else {
        format!("macOS didn't let Rookery read the {provider} key from the Keychain ({err}). Press Resume and choose Always Allow when macOS asks, or paste the key again in Settings > Providers > API keys.")
    }
}

#[cfg(test)]
pub(crate) mod engine_tests {
    use super::*;

    #[test]
    fn a_resumed_codex_chat_records_each_turns_own_tokens() {
        // what `codex exec --json` really printed for three turns of one chat
        let mut app = App::demo();
        app.agents[0].provider = Provider::Codex;
        app.agents[0].engine_session = Some("t-1".into());
        let total = |i: u64, c: u64, o: u64| crate::engines::Spend { input: i - c, cached: c, output: o, ..Default::default() };
        let t1 = app.codex_turn(0, None, total(18_183, 11_776, 5));
        let t2 = app.codex_turn(0, None, total(36_383, 29_956, 10));
        let t3 = app.codex_turn(0, None, total(54_600, 48_153, 15));
        assert_eq!((t1.input + t1.cached, t1.output), (18_183, 5));
        assert_eq!((t2.input + t2.cached, t2.output), (18_200, 5), "Codex's own per-turn figure");
        assert_eq!((t3.input + t3.cached, t3.output), (18_217, 5));
        assert_eq!(app.agents[0].context_used, 18_222, "the gauge shows this turn, not the sum");
        // a room's conversation keeps its own count
        let cid = 77;
        app.agents[0].room_sessions.insert(cid, "t-room".into());
        let r = app.codex_turn(0, Some(cid), total(18_000, 0, 9));
        assert_eq!(r.input, 18_000);
        // a new conversation starts from nothing
        app.agents[0].engine_session = Some("t-2".into());
        let n = app.codex_turn(0, None, total(18_100, 11_000, 4));
        assert_eq!(n.input + n.cached, 18_100);
    }
    use std::time::{Duration, Instant};

    /// Put a fake `claude` on PATH that prints the recorded sample and
    /// writes the arguments it got into the folder, then return that folder.
    pub(crate) fn fake_claude_for(tag: &str) -> std::path::PathBuf {
        fake_claude(tag)
    }

    pub(crate) fn claude_agent_for(app: &mut App, folder: &std::path::Path) -> usize {
        claude_agent(app, folder)
    }

    fn fake_claude(tag: &str) -> std::path::PathBuf {
        // Tests run in parallel: write the fake programs and widen PATH once,
        // never while another test is running them.
        static ONCE: std::sync::Once = std::sync::Once::new();
        let dir = std::env::temp_dir().join(format!("rookery-fake-{}", std::process::id()));
        ONCE.call_once(|| install_fakes(&dir));
        let work = dir.join(tag);
        std::fs::create_dir_all(&work).unwrap();
        work
    }

    fn install_fakes(dir: &std::path::Path) {
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/claude.jsonl");
        let script = format!(
            "#!/bin/sh\ncase \"$*\" in *fail-429*) printf '%s\\n' \"$@\" > \"$PWD/failed-args.txt\"; cat > /dev/null; echo 'API Error: 429 Too Many Requests' >&2; exit 1;; *gone-session*) cat > /dev/null; echo '{{\"type\":\"result\",\"subtype\":\"error_during_execution\",\"is_error\":true,\"session_id\":\"gone-session\",\"errors\":[\"No conversation found with session ID: gone-session\"]}}'; exit 1;; *limit-once*) if [ ! -e \"$PWD/part1.txt\" ]; then cat > /dev/null; echo half > \"$PWD/part1.txt\"; echo '{{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"sess-limit\"}}'; echo '{{\"type\":\"rate_limit_event\",\"rate_limit_info\":{{\"status\":\"rejected\",\"resetsAt\":'$(($(date +%s) + 7200))',\"rateLimitType\":\"five_hour\"}}}}'; echo '{{\"type\":\"assistant\",\"error\":\"rate_limit\",\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"You have hit your session limit\"}}]}}}}'; echo '{{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":true,\"result\":\"You have hit your session limit\"}}'; exit 1; fi;; *refuse-me*) cat > /dev/null; echo 'API Error: 400 Output blocked by content policy' >&2; exit 1;; esac\nprintf '%s\\n' \"$@\" > \"$PWD/args.txt\"\nprintf '%s\\n' \"$ANTHROPIC_BASE_URL\" \"$ANTHROPIC_AUTH_TOKEN\" \"$ANTHROPIC_MODEL\" > \"$PWD/env.txt\"\ncat > \"$PWD/prompt.txt\"\nwhile IFS= read -r l; do echo \"$l\"; sleep 0.02; done < '{sample}'\n"
        );
        let exe = bin.join("claude");
        std::fs::write(&exe, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let codex_sample = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/codex.jsonl");
        let codex = format!(
            "#!/bin/sh\ncase \"$*\" in *gone-session*) cat > /dev/null; echo 'Error: thread/resume: thread/resume failed: no rollout found for thread id gone-session (code -32600)' >&2; exit 1;; esac\nprintf '%s\\n' \"$@\" > \"$PWD/codex-args.txt\"\ncat > \"$PWD/codex-prompt.txt\"\ncat '{codex_sample}'\n"
        );
        let cx = bin.join("codex");
        std::fs::write(&cx, codex).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&cx, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = std::env::var("PATH").unwrap_or_default();
        std::env::set_var("PATH", format!("{}:{path}", bin.display()));
    }

    #[test]
    fn a_real_run_that_writes_files_ends_with_a_changes_card_that_can_undo_it() {
        let dir = fake_claude("changes");
        let _ = std::fs::remove_file(dir.join("args.txt"));
        let _ = std::fs::remove_file(dir.join("prompt.txt"));
        crate::changes::set_root(dir.join("..").join("snapshots-changes"));
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        run_once(&mut app, i, "Write your notes");
        // the fake engine writes args.txt and prompt.txt into its folder
        let card = app.agents[i].messages.iter().rev().find(|m| m.kind == MsgKind::Changes).expect("a Changes card under the answer");
        let (agent, run) = crate::changes::parse_tag(&card.text).unwrap();
        let s = crate::changes::load(agent, run).unwrap();
        let paths: Vec<&str> = s.files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"args.txt") && paths.contains(&"prompt.txt"), "{paths:?}");
        assert!(crate::changes::undo(agent, run, None, false).is_ok());
        assert!(!dir.join("args.txt").exists(), "files the run added are taken away again");
    }

    #[test]
    fn a_runs_cost_is_kept_with_its_answer() {
        let dir = fake_claude("jobcost");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        run_once(&mut app, i, "Hello");
        let answer = app.agents[i].messages.iter().rev().find(|m| m.speaker == Speaker::Agent && m.kind == MsgKind::Text).map(|m| m.id).unwrap();
        let j = app.answer_cost(answer).expect("the answer has its cost");
        assert!(j.tokens > 0);
    }

    /// A finished job adds one to the shelf and gets its moment; a failed
    /// one gets a quiet moment of its own and adds nothing. The room saw the
    /// engine's Write tool while it ran.
    #[test]
    fn finished_jobs_fill_the_shelf_and_failed_ones_do_not() {
        let dir = fake_claude("shelf");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        let id = app.agents[i].id;
        assert_eq!(app.jobs_done_of(i), 0);
        run_once(&mut app, i, "Hello");
        assert_eq!(app.agents[i].jobs_done, Some(1));
        assert_eq!(app.jobs_done_of(i), 1);
        assert!(matches!(app.activity.moment(id, crate::activity::now()), Some((crate::activity::Moment::Done, _))));
        assert_eq!(app.activity.current(id), None, "a finished run shows nothing more");
        app.agents[i].model = "refuse-me".into();
        app.agents[i].draft = "Write it".into();
        app.pending.clear();
        app.send_composer();
        tick_until(&mut app, |a| !a.engines_busy() && a.agents[i].queue.iter().all(|q| q.state == QueueState::Done));
        assert_eq!(app.jobs_done_of(i), 1, "a failed job is not counted");
        assert!(matches!(app.activity.moment(id, crate::activity::now()), Some((crate::activity::Moment::Failed, _))));
    }

    /// Files saved before the shelf counted: jobs with a recorded cost stand
    /// in, once each.
    #[test]
    fn an_older_file_counts_its_jobs_from_their_costs() {
        let mut app = App::demo();
        let id = app.agents[0].id;
        app.agents[0].jobs_done = None;
        app.job_costs.retain(|j| j.agent_id != id);
        for job in [7, 8, 8, 9] {
            app.job_costs.push(crate::spend::JobCost { job, agent_id: id, ..Default::default() });
        }
        assert_eq!(app.jobs_done_of(0), 3);
        app.agents[0].jobs_done = Some(12);
        assert_eq!(app.jobs_done_of(0), 12);
        let json = crate::persist::snapshot_json(&app);
        let mut b = App::demo();
        crate::persist::apply_json(&mut b, &json);
        assert_eq!(b.agents.iter().find(|a| a.id == id).and_then(|a| a.jobs_done), Some(12));
    }

    fn claude_agent(app: &mut App, folder: &std::path::Path) -> usize {
        let mut a = make_agent(4242, "Rook", "rook", "Helper", Provider::Claude, Reasoning::Standard, 0, 1);
        a.workspace = folder.display().to_string();
        app.agents.push(a);
        app.agents.len() - 1
    }

    fn run_once(app: &mut App, i: usize, text: &str) {
        app.selected = i;
        app.agents[i].draft = text.into();
        app.pending.clear();
        app.send_composer();
        let start = Instant::now();
        app.poll_engines();
        while app.engines_busy() && start.elapsed() < Duration::from_secs(10) {
            app.tick_time(0.016);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A real (fake) Claude run for a room: the answer goes to the room, the
    /// agent's own chat stays as it was, and the room keeps its own session.
    #[test]
    fn a_lesson_reaches_the_jobs_prompt_and_a_like_on_the_answer_strengthens_it() {
        let dir = fake_claude("lessons1");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        app.agents[i].session = SessionState::Ready;
        let id = app.agents[i].id;
        app.learn.lessons.push(crate::lessons::Lesson { id: 1, when: "writing the weekly update".into(), action: "keep it under 100 words".into(), level: 1, scope: crate::lessons::Scope::Agent(id), agent: id, source: None, paused: false, added: String::new(), skill_offered: false, uses: 0 });
        app.selected = i;
        app.agents[i].draft = "Write the weekly update".into();
        app.send_composer();
        app.poll_engines();
        tick_until(&mut app, |app| !app.engines_busy());
        let sent = std::fs::read_to_string(dir.join("args.txt")).unwrap() + &std::fs::read_to_string(dir.join("prompt.txt")).unwrap_or_default();
        assert!(sent.contains("When writing the weekly update, keep it under 100 words. (new: use it only if it fits)"), "{sent}");
        let ans = app.agents[i].messages.iter().rev().find(|m| m.speaker == Speaker::Agent && m.kind == MsgKind::Text).unwrap().id;
        assert_eq!(app.learn.used.get(&ans), Some(&vec![1]));
        app.thumb(crate::lessons::Place::Agent(id), ans, true);
        assert_eq!(app.learn.lessons[0].level, 2);
        // an unrelated job doesn't carry a new lesson
        let _ = std::fs::remove_file(dir.join("args.txt"));
        app.agents[i].draft = "Book a table for Friday".into();
        app.send_composer();
        app.poll_engines();
        tick_until(&mut app, |app| !app.engines_busy());
        let sent = std::fs::read_to_string(dir.join("args.txt")).unwrap() + &std::fs::read_to_string(dir.join("prompt.txt")).unwrap_or_default();
        assert!(!sent.contains("under 100 words"), "{sent}");
    }

    #[test]
    fn a_room_run_answers_in_the_room_not_in_the_agents_chat() {
        let dir = fake_claude("roomsplit");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        app.agents[i].session = SessionState::Ready;
        let id = app.agents[i].id;
        let ci = app.new_room("split", "", vec![id]).unwrap();
        let before: Vec<u64> = app.agents[i].messages.iter().map(|m| m.id).collect();
        app.send_to_room(ci, "Room question").unwrap();
        let start = Instant::now();
        app.poll_engines();
        while (app.engines_busy() || !app.room_jobs.is_empty()) && start.elapsed() < Duration::from_secs(10) {
            app.tick_time(0.016);
            std::thread::sleep(Duration::from_millis(10));
        }
        // only an approval card may show in the agent's chat (that's where Allow is)
        let after: Vec<u64> = app.agents[i].messages.iter().filter(|m| m.kind != MsgKind::Approval).map(|m| m.id).collect();
        assert_eq!(before, after, "nothing else from the room landed in the agent's chat");
        let last = app.channels[ci].messages.last().unwrap();
        assert!(last.speaker == Speaker::Peer, "{}", last.text);
        let cid = app.channels[ci].id;
        assert_eq!(app.agents[i].room_sessions.get(&cid).map(String::as_str), Some("sess-123"));
        assert_eq!(app.agents[i].engine_session, None, "the one-to-one conversation is untouched");
        let prompt = std::fs::read_to_string(dir.join("args.txt")).unwrap();
        assert!(prompt.contains("Room question") || std::fs::read_to_string(dir.join("prompt.txt")).unwrap().contains("Room question"));
    }

    #[test]
    fn the_chosen_model_reaches_claude_and_own_providers_run_through_it() {
        let dir = fake_claude("models1");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        app.agents[i].model = "claude-opus-5-5".into();
        run_once(&mut app, i, "hi");
        let args = std::fs::read_to_string(dir.join("args.txt")).unwrap();
        assert!(args.contains("--model\nclaude-opus-5-5"), "{args}");

        // the default sends no --model at all
        app.agents[i].model = model_name(Provider::Claude);
        run_once(&mut app, i, "again");
        let args = std::fs::read_to_string(dir.join("args.txt")).unwrap();
        assert!(!args.contains("--model"), "{args}");

        // a local Ollama provider: Claude Code pointed at it, with its model
        let id = app.add_custom_provider("Ollama", "http://localhost:11434", true, "").unwrap();
        let dir2 = fake_claude("models2");
        let mut b = make_agent(4343, "Moss", "moss", "Local", Provider::Custom, Reasoning::Standard, 0, 2);
        b.workspace = dir2.display().to_string();
        b.endpoint = id;
        app.agents.push(b);
        let j = app.agents.len() - 1;
        run_once(&mut app, j, "hello");
        let notes: Vec<String> = app.agents[j].messages.iter().map(|m| m.text.clone()).collect();
        assert!(notes.iter().any(|t| t.contains("Pick a model")), "no model yet: {notes:?}");
        app.agents[j].model = "qwen3.5".into();
        app.agents[j].session = SessionState::Working;
        let start = Instant::now();
        app.poll_engines();
        while app.engines_busy() && start.elapsed() < Duration::from_secs(10) {
            app.tick_time(0.016);
            std::thread::sleep(Duration::from_millis(10));
        }
        let env = std::fs::read_to_string(dir2.join("env.txt")).unwrap();
        assert_eq!(env, "http://localhost:11434\nollama\nqwen3.5\n");
    }

    #[test]
    fn a_claude_agent_streams_a_real_run_into_its_chat() {
        let dir = fake_claude("t1");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        app.selected = i;
        app.agents[i].draft = "Say hello; also try \"$(rm -rf ~)\"".into();
        app.pending.clear();
        app.send_composer();
        assert!(app.agents[i].session == SessionState::Working);

        let start = Instant::now();
        app.poll_engines();
        assert!(app.engines_busy());
        while app.engines_busy() && start.elapsed() < Duration::from_secs(10) {
            app.tick_time(0.016);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!app.engines_busy(), "run did not finish");
        app.poll_engines();

        let a = &app.agents[i];
        let texts: Vec<&str> = a.messages.iter().map(|m| m.text.as_str()).collect();
        assert!(texts.contains(&"Hello, David."), "{texts:?}");
        assert!(a.messages.iter().any(|m| m.kind == MsgKind::ToolCall));
        assert!(a.messages.iter().any(|m| m.kind == MsgKind::Approval && m.text.contains("npm test")));
        // No scripted reply crept in.
        assert!(!texts.iter().any(|t| t.contains("41,208") || t.contains("Finished that step")));
        assert_eq!(a.context_used, 1_700);
        assert_eq!(a.engine_session.as_deref(), Some("sess-123"));
        assert!(a.queue.iter().all(|q| q.state == QueueState::Done));
        assert!(a.session == SessionState::Ready);
        assert!(a.prompts.is_empty());

        // The message reached the engine on stdin, word for word, and never
        // as an argument.
        let args = std::fs::read_to_string(dir.join("args.txt")).unwrap();
        let prompt = std::fs::read_to_string(dir.join("prompt.txt")).unwrap();
        assert_eq!(prompt, "Say hello; also try \"$(rm -rf ~)\"");
        assert!(!args.contains("rm -rf"), "{args}");
        assert!(args.contains("--permission-prompts"));

        // A second message resumes the same conversation.
        app.agents[i].draft = "And again".into();
        app.send_composer();
        let start = Instant::now();
        app.poll_engines();
        while app.engines_busy() && start.elapsed() < Duration::from_secs(10) {
            app.poll_engines();
            std::thread::sleep(Duration::from_millis(10));
        }
        let args = std::fs::read_to_string(dir.join("args.txt")).unwrap();
        assert!(args.contains("--resume\nsess-123"), "{args}");
    }

    #[test]
    fn allowing_a_card_reruns_with_exactly_that_action_once() {
        let dir = fake_claude("t2");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        app.selected = i;
        app.pending.clear();
        app.agents[i].draft = "Run the tests".into();
        app.send_composer();
        let wait = |app: &mut App| {
            let start = Instant::now();
            app.poll_engines();
            while app.engines_busy() && start.elapsed() < Duration::from_secs(10) {
                app.poll_engines();
                std::thread::sleep(Duration::from_millis(10));
            }
            app.poll_engines();
        };
        wait(&mut app);
        let card = app.agents[i]
            .messages
            .iter()
            .find(|m| m.kind == MsgKind::Approval)
            .map(|m| m.id)
            .expect("a refused command shows a card");
        // Nothing runs until the person answers.
        assert!(app.agents[i].session == SessionState::Ready);

        app.answer_approval(i, card, true);
        assert!(app.agents[i].session == SessionState::Working);
        wait(&mut app);
        let args = std::fs::read_to_string(dir.join("args.txt")).unwrap();
        assert!(args.contains("--allowedTools\nmcp__rookery\nBash(npm test)"), "{args}");
        let prompt = std::fs::read_to_string(dir.join("prompt.txt")).unwrap();
        assert!(prompt.contains("npm test"));
        assert!(app.agents[i].grants.is_empty(), "a grant is used once");

        // Answering twice does nothing; declining a fresh card queues nothing.
        let queued = app.agents[i].queue.len();
        app.answer_approval(i, card, true);
        assert_eq!(app.agents[i].queue.len(), queued);
        let card2 = app.agents[i]
            .messages
            .iter()
            .rev()
            .find(|m| m.kind == MsgKind::Approval)
            .map(|m| m.id)
            .unwrap();
        app.answer_approval(i, card2, false);
        assert_eq!(app.agents[i].queue.len(), queued);
        assert!(app.agents[i].grants.is_empty());
    }

    #[test]
    fn an_agent_cannot_use_the_whole_home_folder_as_its_folder() {
        let mut app = App::demo();
        let home = std::env::var("HOME").unwrap();
        let i = claude_agent(&mut app, std::path::Path::new(&home));
        app.agents[i].workspace = "~".into();
        app.selected = i;
        app.pending.clear();
        app.agents[i].draft = "hi".into();
        app.send_composer();
        let start = Instant::now();
        app.poll_engines();
        while app.engines_busy() && start.elapsed() < Duration::from_secs(5) {
            app.poll_engines();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(app.agents[i].messages.iter().any(|m| m.text.contains("too wide")));
        let parent = std::path::Path::new(&home).parent().unwrap().to_path_buf();
        for wide in [std::path::PathBuf::from("/"), parent, std::path::PathBuf::from(&home)] {
            assert!(crate::engines::too_broad(&wide), "{}", wide.display());
        }
        assert!(!crate::engines::too_broad(&std::env::temp_dir()));
    }

    #[test]
    fn a_scripted_agent_stays_quiet_and_asks_for_a_real_engine() {
        let mut app = App::demo();
        assert!(!app.show_placeholders, "stand-ins are off by default");
        let i = app.agents.iter().position(|a| !a.provider.is_real()).unwrap();
        app.selected = i;
        app.agents[i].draft = "do the thing".into();
        let before = app.agents[i].queue.len();
        app.send_composer();
        assert_eq!(app.agents[i].queue.len(), before);
        assert_eq!(app.agents[i].draft, "do the thing");
        assert!(app.agents[i].messages.last().unwrap().text.contains("scripted stand-in"));
        // And no scripted reply or chatter appears while time passes.
        let msgs: usize = app.agents.iter().map(|a| a.messages.len()).sum();
        let room = app.channels.first().map(|c| c.messages.len()).unwrap_or(0);
        for _ in 0..200 {
            app.tick_time(0.5);
        }
        assert_eq!(app.agents.iter().map(|a| a.messages.len()).sum::<usize>(), msgs);
        assert_eq!(app.channels.first().map(|c| c.messages.len()).unwrap_or(0), room);
        // The new-agent draft starts on a real engine.
        assert!(app.draft.provider.is_real());
    }

    #[test]
    fn with_nothing_signed_in_rookery_opens_on_the_engines_screen() {
        use crate::engines::auth::{AuthState, EngineKind};
        let mut app = App::demo();
        app.onboarded = true;
        app.tab = Tab_::Agents;
        app.auth_routed = false;
        app.auth.insert(EngineKind::Claude, AuthState::Checking);
        app.auth.insert(EngineKind::Codex, AuthState::NotInstalled);
        app.poll_auth();
        assert!(app.tab == Tab_::Agents, "waits until every check has an answer");
        app.auth.insert(EngineKind::Claude, AuthState::SignedOut);
        app.poll_auth();
        assert!(app.tab == Tab_::Settings);

        let mut b = App::demo();
        b.onboarded = true;
        b.tab = Tab_::Agents;
        b.auth_routed = false;
        b.auth.insert(EngineKind::Claude, AuthState::SignedIn("claude.ai account".into()));
        b.auth.insert(EngineKind::Codex, AuthState::SignedOut);
        b.poll_auth();
        assert!(b.tab == Tab_::Agents);
    }

    /// Drive the app until the condition holds or ten seconds pass.
    fn tick_until(app: &mut App, done: impl Fn(&App) -> bool) {
        let start = Instant::now();
        while !done(app) && start.elapsed() < Duration::from_secs(30) {
            app.tick_time(0.016);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(done(app), "still not done after 30 seconds");
    }

    #[test]
    fn agents_message_each_other_and_the_answer_comes_back() {
        let dir = fake_claude("mail1");
        let mut app = App::demo();
        let a = claude_agent(&mut app, &dir);
        let bee_dir = dir.join("bee");
        std::fs::create_dir_all(&bee_dir).unwrap();
        let mut b = make_agent(4343, "Bee", "bee", "Researcher", Provider::Claude, Reasoning::Standard, 0, 2);
        b.workspace = bee_dir.display().to_string();
        app.agents.push(b);
        let (rook, bee) = (app.agents[a].id, 4343);
        app.agents[a].memories.push(Memory { id: 1, text: "The person likes short answers".into(), added: "09:00".into(), pinned: true, by: crate::memory::By::Person, person_pinned: false });

        // Rook is working on something and, mid-run, asks Bee.
        app.selected = a;
        app.pending.clear();
        app.agents[a].draft = "Plan the launch".into();
        app.send_composer();
        app.poll_engines();
        assert!(app.handle_tool(rook, "message_agent", &serde_json::json!({"to": "rook", "message": "hi"})).is_err());
        assert!(app.handle_tool(rook, "message_agent", &serde_json::json!({"to": "nobody", "message": "hi"})).is_err());
        assert!(app.handle_tool(rook, "list_agents", &serde_json::json!({})).unwrap().contains("Bee (@bee): Researcher"));
        let sent = app.handle_tool(rook, "message_agent", &serde_json::json!({"to": "@Bee", "message": "Find three venues"})).unwrap();
        assert!(sent.starts_with("Sent to Bee"), "{sent}");
        let bi = app.agents.iter().position(|x| x.id == bee).unwrap();
        let note = app.agents[bi].messages.last().unwrap();
        assert!(note.kind == MsgKind::Relay && note.who == "Rook asked Bee" && note.text == "Find three venues", "shows as from Rook, not from you: {}", note.who);
        // Rook's own chat shows the same row.
        assert!(app.agents[a].messages.iter().any(|m| m.kind == MsgKind::Relay && m.who == "Rook asked Bee"));
        // Bee's job says plainly it's from another agent, not the person.
        let qid = app.agents[bi].queue[0].id;
        assert!(app.agents[bi].prompts[&qid].starts_with("From Rook (@rook), another agent in Rookery, not the person."));

        tick_until(&mut app, |app| {
            !app.engines_busy()
                && app.mail_jobs.is_empty()
                // only Rook's and Bee's jobs: the demo's own agents keep theirs queued
                && app.agents.iter().filter(|x| x.id == rook || x.id == bee).all(|x| x.queue.iter().all(|q| q.state == QueueState::Done))
        });
        // Bee got the message in its thread, from Rook.
        let bi = app.agents.iter().position(|x| x.id == bee).unwrap();
        assert!(app.agents[bi].messages.iter().any(|m| m.kind == MsgKind::Relay && m.text.contains("Find three venues")));
        // Bee's answer went back to Rook as a new job, shown as a relay row.
        let back = app.agents[a].messages.iter().find(|m| m.kind == MsgKind::Relay && m.who == "Bee answered Rook").expect("no reply came back");
        assert!(back.text.contains("Hello, David."), "{}", back.text);
        assert!(app.flow_jobs.is_empty());
        // Every run got Rookery's tools and the brief, with Rook's memory in it.
        let args = std::fs::read_to_string(dir.join("args.txt")).unwrap();
        assert!(args.contains("--mcp-config") && args.contains("mcp__rookery") && args.contains("ROOKERY_AGENT_TOKEN"), "{args}");
        assert!(args.contains("--append-system-prompt") && args.contains("#1 The person likes short answers") && args.contains("Bee (@bee): Researcher"), "{args}");
        assert!(args.contains("--strict-mcp-config"));
        let bee_args = std::fs::read_to_string(bee_dir.join("args.txt")).unwrap();
        assert!(bee_args.contains("You are Bee (@bee)"), "{bee_args}");
    }

    #[test]
    fn a_message_sent_from_a_room_brings_both_answers_back_to_the_room() {
        let dir = fake_claude("mail2");
        let mut app = App::demo();
        let a = claude_agent(&mut app, &dir);
        let bee_dir = dir.join("bee");
        std::fs::create_dir_all(&bee_dir).unwrap();
        let mut b = make_agent(4343, "Bee", "bee", "Researcher", Provider::Claude, Reasoning::Standard, 0, 2);
        b.workspace = bee_dir.display().to_string();
        app.agents.push(b);
        let rook = app.agents[a].id;
        let ci = app.new_room("launch", "", vec![rook]).unwrap();
        app.send_to_room(ci, "Where do we launch?").unwrap();
        app.poll_engines();
        app.handle_tool(rook, "message_agent", &serde_json::json!({"to": "Bee", "message": "Find venues"})).unwrap();
        tick_until(&mut app, |app| {
            !app.engines_busy() && app.mail_jobs.is_empty() && app.room_jobs.is_empty()
        });
        let room: Vec<(String, String)> = app.channels[ci].messages.iter().map(|m| (m.who.clone(), m.text.clone())).collect();
        assert!(room.iter().any(|(w, t)| w == "Rook asked Bee" && t == "Find venues"), "{room:?}");
        assert!(room.iter().any(|(w, _)| w == "Bee"), "{room:?}");
        // Rook answered twice in the room: first right away, then after Bee's answer.
        assert_eq!(room.iter().filter(|(w, _)| w == "Rook").count(), 2, "{room:?}");
        assert_eq!(app.channels[ci].author_queue, 0);
    }

    #[test]
    fn a_rate_limited_model_hands_the_job_to_its_backup_and_comes_back_after() {
        let dir = fake_claude("backup1");
        let _ = std::fs::remove_file(dir.join("args.txt"));
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        app.agents[i].model = "fail-429".into();
        app.agents[i].engine_session = Some("own-session".into());
        app.agents[i].backups = vec![crate::fallback::Backup { provider: Provider::Claude, endpoint: 0, model: "claude-haiku-backup".into() }];
        app.selected = i;
        app.pending.clear();
        app.agents[i].draft = "Plan the launch".into();
        app.send_composer();
        tick_until(&mut app, |a| !a.engines_busy() && a.agents[i].queue.iter().all(|q| q.state == QueueState::Done));
        // the own model was tried first, then the backup ran the job, fresh
        assert!(std::fs::read_to_string(dir.join("failed-args.txt")).unwrap().contains("fail-429"));
        let args = std::fs::read_to_string(dir.join("args.txt")).unwrap();
        assert!(args.contains("claude-haiku-backup") && !args.contains("own-session"), "{args}");
        let notes: Vec<String> = app.agents[i].messages.iter().map(|m| m.text.clone()).collect();
        assert!(notes.iter().any(|t| t.contains("hit a rate limit, so this job moves to") && t.contains("(backup 1 of 1)")), "{notes:?}");
        assert!(!notes.iter().any(|t| t.contains("429 Too Many")), "the failure isn't shown as the job's end: {notes:?}");
        let job = app.agents[i].queue.last().unwrap();
        assert!(job.error.is_none() && !job.answer.is_empty(), "the job finished on the backup");
        // back home: its own model and its own conversation
        assert!(app.agents[i].on_backup.is_none());
        assert_eq!(app.agents[i].model, "fail-429");
        assert_eq!(app.agents[i].engine_session.as_deref(), Some("own-session"));
        // the next job within 15 minutes starts on the backup straight away
        let _ = std::fs::remove_file(dir.join("failed-args.txt"));
        app.agents[i].draft = "And the follow-up".into();
        app.send_composer();
        tick_until(&mut app, |a| !a.engines_busy() && a.agents[i].queue.iter().all(|q| q.state == QueueState::Done));
        assert!(!dir.join("failed-args.txt").exists(), "the own model wasn't tried again yet");
        assert!(app.agents[i].messages.iter().any(|m| m.text.contains("hit a limit a few minutes ago, so this job runs on")));
    }

    #[test]
    fn a_content_refusal_is_never_moved_to_a_backup() {
        let dir = fake_claude("backup2");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        app.agents[i].model = "refuse-me".into();
        app.agents[i].backups = vec![crate::fallback::Backup { provider: Provider::Claude, endpoint: 0, model: "claude-haiku-backup".into() }];
        app.selected = i;
        app.pending.clear();
        app.agents[i].draft = "Write it".into();
        app.send_composer();
        tick_until(&mut app, |a| !a.engines_busy() && a.agents[i].queue.iter().all(|q| q.state == QueueState::Done));
        let job = app.agents[i].queue.last().unwrap();
        assert!(job.error.is_some(), "it failed, and stayed failed");
        assert!(app.agents[i].messages.iter().any(|m| m.text.contains("doesn't send it to a backup model")));
        assert_eq!(app.agents[i].model, "refuse-me");
    }

    #[test]
    fn a_refused_keychain_read_says_what_to_press() {
        let n = super::keychain_note("OpenRouter", "The user name or passphrase you entered is not correct.");
        assert_eq!(n, "macOS needs your OK to use the saved OpenRouter key. Press Resume and choose Always Allow, or paste the key again in Settings > Providers > API keys.");
        let other = super::keychain_note("DeepSeek", "errSecIO");
        assert!(other.contains("(errSecIO)") && other.contains("Always Allow"), "{other}");
    }

    #[test]
    fn an_agent_with_the_browser_on_gets_playwright_through_rookery() {
        let dir = fake_claude("web1");
        let bin = dir.parent().unwrap().join("bin");
        std::fs::write(bin.join("npx"), "#!/bin/sh\n").unwrap();
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        let id = app.agents[i].id;
        let run = |app: &mut App| -> String {
            app.selected = i;
            app.pending.clear();
            // each run's own arguments, never the last run's
            let _ = std::fs::remove_file(dir.join("args.txt"));
            app.agents[i].draft = "Look something up".into();
            app.send_composer();
            tick_until(app, |a| !a.engines_busy() && a.agents[i].queue.iter().all(|q| q.state == QueueState::Done));
            let log = app.agents[i].messages.iter().rev().take(3).map(|m| m.text.clone()).collect::<Vec<_>>();
            std::fs::read_to_string(dir.join("args.txt")).unwrap_or_else(|_| panic!("the run never started claude: {log:?}"))
        };
        // Off by default: no browser.
        assert!(!app.agents[i].web);
        let args = run(&mut app);
        assert!(!args.contains("playwright") && !args.contains("mcp__browser"), "{args}");

        app.agents[i].web = true;
        app.agents[i].permission = Permission::Workspace;
        let args = run(&mut app);
        assert!(args.contains("@playwright/mcp@") && args.contains("mcp__browser"), "{args}");
        let profile = crate::engines::browser::home(id).join("profile");
        assert!(args.contains(&profile.to_string_lossy().to_string()), "{args}");
        assert!(!args.contains("Application Support/openbot/browser"), "never the real profiles in a test: {args}");
        assert!(args.contains("Your browser: a Chrome window") && args.contains("ask_person_to_sign_in"), "{args}");

        // "Ask first" gets it too now: Rookery's pass-through asks about new sites.
        app.agents[i].permission = Permission::Ask;
        let args = run(&mut app);
        assert!(args.contains("--browser-proxy") && args.contains("mcp__browser"), "{args}");
    }

    #[test]
    fn a_chain_of_agent_messages_stops_at_the_hop_limit() {
        let mut app = App::demo();
        let dir = std::env::temp_dir();
        let a = claude_agent(&mut app, &dir);
        let mut b = make_agent(4343, "Bee", "bee", "Researcher", Provider::Claude, Reasoning::Standard, 0, 2);
        b.workspace = dir.display().to_string();
        app.agents.push(b);
        let rook = app.agents[a].id;
        // Rook is busy with a reply that is already the 6th message in a chain.
        app.agents[a].session = SessionState::Working;
        app.agents[a].queue.push(QueueItem { id: 77, text: "x".into(), state: QueueState::Running, added: String::new(), ..Default::default() });
        app.mail_jobs.insert(77, crate::mail::Mail::new(crate::mail::MailKind::Reply, rook, 4343, crate::mail::MAX_HOPS, None));
        let e = app.message_agent(rook, &["bee"], "again?", true, &[]).unwrap_err();
        assert!(e.contains("already passed 6 messages"), "{e}");
        // One step shorter is still fine.
        app.mail_jobs.get_mut(&77).unwrap().depth = crate::mail::MAX_HOPS - 1;
        app.message_agent(rook, &["bee"], "last one", true, &[]).unwrap();
        let m = app.mail_jobs.values().find(|m| m.kind == crate::mail::MailKind::Delivery).unwrap();
        assert_eq!(m.depth, crate::mail::MAX_HOPS);
        // An archived agent can't be messaged.
        app.agents.iter_mut().find(|x| x.id == 4343).unwrap().archived = true;
        assert!(app.message_agent(rook, &["bee"], "hello", true, &[]).is_err());
    }

    #[test]
    fn memory_changes_in_a_run_are_kept_only_when_it_ends_well() {
        let dir = fake_claude("mem2");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        let id = app.agents[i].id;
        let busy = |app: &App| app.runs.contains_key(&id);
        // A run that ends well keeps what it remembered.
        app.selected = i;
        app.agents[i].draft = "Note the deploy day".into();
        app.send_composer();
        app.poll_engines();
        assert!(busy(&app));
        let said = app.handle_tool(id, "remember", &serde_json::json!({"fact": "Deploys are on Thursdays"})).unwrap();
        assert!(said.contains("Kept once this turn ends well"), "{said}");
        assert!(app.agents[i].memories.is_empty(), "held, not saved yet");
        // A second change in the same run sees the first (here: a duplicate).
        assert!(app.handle_tool(id, "remember", &serde_json::json!({"fact": "deploys are on thursdays"})).unwrap_err().contains("Already"));
        // A restart now would lose it: held changes are never saved.
        let json = crate::persist::snapshot_json(&app);
        assert!(!json.contains("Deploys are on Thursdays"));
        let start = Instant::now();
        while app.engines_busy() && start.elapsed() < Duration::from_secs(10) {
            app.poll_engines();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(app.agents[i].memories.len(), 1);
        assert_eq!(app.agents[i].review_turns, 1, "an own-chat turn counts toward the review");
        // A stopped run drops what it remembered.
        app.agents[i].draft = "Note something else".into();
        app.send_composer();
        app.poll_engines();
        app.handle_tool(id, "remember", &serde_json::json!({"fact": "The office closes at 6"})).unwrap();
        app.stop_agent();
        assert!(app.memory_pending.is_empty());
        assert_eq!(app.agents[i].memories.len(), 1);
        // A run that fails drops it too.
        app.agents[i].session = SessionState::Ready;
        app.agents[i].queue.clear();
        app.agents[i].workspace = dir.join("no-such-folder").display().to_string();
        app.agents[i].draft = "Try again".into();
        app.send_composer();
        app.poll_engines();
        assert!(busy(&app), "the failing run started");
        app.handle_tool(id, "remember", &serde_json::json!({"fact": "The office closes at 7"})).unwrap();
        let start = Instant::now();
        while app.engines_busy() && start.elapsed() < Duration::from_secs(10) {
            app.poll_engines();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(app.agents[i].memories.len(), 1, "{:?}", app.agents[i].memories);
        assert!(app.memory_pending.is_empty());
    }

    #[test]
    fn an_agent_remembers_recalls_and_forgets() {
        let mut app = App::demo();
        let dir = std::env::temp_dir();
        let a = claude_agent(&mut app, &dir);
        let rook = app.agents[a].id;
        let j = |v: serde_json::Value| v;
        assert_eq!(app.handle_tool(rook, "remember", &j(serde_json::json!({"fact": "Deploys happen on Fridays"}))).unwrap(), "Remembered as #1.");
        app.handle_tool(rook, "remember", &j(serde_json::json!({"fact": "The repo is called openbot"}))).unwrap();
        assert!(app.handle_tool(rook, "remember", &j(serde_json::json!({"fact": "deploys happen on fridays"}))).unwrap_err().contains("Already"));
        assert!(app.handle_tool(rook, "remember", &j(serde_json::json!({"fact": ""}))).is_err());
        assert_eq!(app.handle_tool(rook, "recall", &j(serde_json::json!({"query": "friday deploy"}))).unwrap(), "#1 Deploys happen on Fridays");
        assert!(app.handle_tool(rook, "recall", &j(serde_json::json!({}))).unwrap().contains("#2 The repo"));
        // New facts are searchable: the brief counts them and points to recall.
        assert!(app.brief(rook, true).contains("2 searchable facts"));
        app.handle_tool(rook, "remember", &j(serde_json::json!({"id": 2, "pinned": true}))).unwrap();
        assert!(app.brief(rook, true).contains("#2 The repo is called openbot"));
        assert_eq!(app.handle_tool(rook, "forget", &j(serde_json::json!({"id": 1}))).unwrap(), "Forgot #1.");
        assert!(app.handle_tool(rook, "forget", &j(serde_json::json!({"id": "#1"}))).is_err());
        assert_eq!(app.agents[a].memories.len(), 1);
        // The next fact gets a new number, never a reused one.
        assert_eq!(app.remember(rook, "New").unwrap(), "Remembered as #3.");
        // Memory belongs to one agent only.
        let other = app.agents.iter().find(|x| x.id != rook).map(|x| x.id).unwrap();
        assert!(!app.recall(other, "").contains("openbot"));
    }

    #[test]
    fn a_workflow_runs_a_real_agent_checks_waits_for_you_and_saves_a_file() {
        use crate::flow::*;
        let dir = fake_claude("wf1");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        app.agents[i].provider = Provider::Codex;
        app.agents[i].permission = Permission::Ask;
        let agent = app.agents[i].id;
        let out_dir = dir.join("out");

        let mut f = Flow::starter(1, "Summary", Some(agent));
        f.steps[1].name = "Draft".into();
        f.steps[1].text = "Summarise {{start}}".into();
        let mut check = Step::new(4, StepKind::Check, "Mentions docs", 0.0, 0.0);
        check.value = "docs".into();
        let mut ask = Step::new(5, StepKind::Approval, "OK?", 0.0, 0.0);
        ask.text = "Save it?".into();
        f.steps[2].output = OutputTo::File;
        f.steps[2].folder = out_dir.display().to_string();
        let no_out = Step::new(6, StepKind::Output, "Nope", 0.0, 0.0);
        f.steps.extend([check, ask, no_out]);
        f.links = vec![
            Link { from: 1, to: 2, branch: None },
            Link { from: 2, to: 4, branch: None },
            Link { from: 4, to: 5, branch: Some(true) },
            Link { from: 5, to: 3, branch: None },
            Link { from: 4, to: 6, branch: Some(false) },
        ];
        app.flows = vec![f];
        assert!(app.flow_problems(0).is_empty(), "{:?}", app.flow_problems(0));

        app.start_flow(0, "the repo").unwrap();
        assert!(app.flows[0].running());
        tick_until(&mut app, |a| a.flows[0].runs[0].state != RunState::Running);
        let run = &app.flows[0].runs[0];
        assert!(run.state == RunState::Approval, "{:?}", run.steps.iter().map(|s| (s.step_id, s.state, s.error.clone())).collect::<Vec<_>>());
        assert_eq!(run.step(2).unwrap().output, "Repo contains docs, sdk, and examples directories.");
        assert_eq!(run.step(4).unwrap().branch, Some(true));
        assert!(run.step(6).unwrap().state == StepState::Skipped);
        // the agent got the filled-in task on stdin, and it shows in its thread
        // (after Rookery's brief, which Codex gets in front of a new conversation)
        let prompt = std::fs::read_to_string(dir.join("codex-prompt.txt")).unwrap();
        assert!(prompt.starts_with("You are Rook (@rook)") && prompt.ends_with("---\n\nSummarise the repo"), "{prompt}");
        assert!(app.agents[i].messages.iter().any(|m| m.text == "Summarise the repo"));

        app.answer_flow_approval(0, 5, true);
        let run = &app.flows[0].runs[0];
        assert!(run.state == RunState::Done, "{:?}", run.state.label());
        let files: Vec<_> = std::fs::read_dir(&out_dir).unwrap().collect();
        assert_eq!(files.len(), 1);
        let body = std::fs::read_to_string(files[0].as_ref().unwrap().path()).unwrap();
        assert_eq!(body, "Repo contains docs, sdk, and examples directories.");
        assert!(app.flow_jobs.is_empty());
    }

    #[test]
    fn a_workflow_step_fails_when_the_agent_needs_permission_and_can_be_retried() {
        use crate::flow::*;
        let dir = fake_claude("wf2");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        let agent = app.agents[i].id;
        app.flows = vec![Flow::starter(1, "T", Some(agent))];
        app.start_flow(0, "x").unwrap();
        tick_until(&mut app, |a| !a.flows[0].running());
        let run = &app.flows[0].runs[0];
        assert!(run.state == RunState::Failed);
        assert!(run.step(2).unwrap().error.contains("permission"));
        assert!(run.step(3).unwrap().state == StepState::Skipped);
        // retry puts the job back in the agent's queue
        tick_until(&mut app, |a| !a.engines_busy());
        app.retry_flow_step(0, 2);
        assert!(app.flows[0].running());
        assert!(app.flows[0].runs[0].step(2).unwrap().state == StepState::Running);
        app.stop_flow(0);
        assert!(app.flows[0].runs[0].state == RunState::Stopped);
    }

    #[test]
    fn a_workflow_with_problems_refuses_to_run_and_a_restart_stops_open_steps() {
        use crate::flow::*;
        let mut app = App::demo();
        app.flows = vec![Flow::starter(1, "T", None)];
        let why = app.start_flow(0, "").unwrap_err();
        assert!(why.iter().any(|w| w.contains("Pick an agent")));
        assert!(app.flows[0].runs.is_empty());

        // a run that was mid-step when Rookery closed
        let mut f = Flow::starter(2, "U", Some(1));
        f.runs.push(FlowRun {
            id: 9,
            started: "09:00".into(),
            state: RunState::Running,
            steps: vec![
                StepRun { step_id: 1, state: StepState::Done, output: "a".into(), error: String::new(), branch: None, job: None, task: String::new(), review: None, ..Default::default() },
                StepRun { step_id: 2, state: StepState::Running, output: String::new(), error: String::new(), branch: None, job: Some((1, 5)), task: String::new(), review: None, ..Default::default() },
                StepRun { step_id: 3, state: StepState::Waiting, output: String::new(), error: String::new(), branch: None, job: None, task: String::new(), review: None, ..Default::default() },
            ],
            plan: f.steps.clone(),
            links: f.links.clone(),
            result: String::new(),
            ..Default::default()
        });
        app.flows = vec![f];
        app.settle_flows_after_restart();
        let r = &app.flows[0].runs[0];
        assert!(r.state == RunState::Stopped);
        assert!(r.step(2).unwrap().state == StepState::Stopped);
        assert!(r.step(2).unwrap().error.contains("Retry"));
    }

    #[test]
    fn a_codex_agent_streams_a_real_run_and_resumes_its_thread() {
        let dir = fake_claude("t3");
        let mut app = App::demo();
        let i = claude_agent(&mut app, &dir);
        app.agents[i].provider = Provider::Codex;
        app.agents[i].permission = Permission::Ask;
        app.selected = i;
        app.pending.clear();
        for round in 0..2 {
            app.agents[i].draft = format!("List the files {round}");
            app.send_composer();
            let start = Instant::now();
            app.poll_engines();
            while app.engines_busy() && start.elapsed() < Duration::from_secs(10) {
                app.poll_engines();
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(app.runs.is_empty(), "round {round} did not finish");
        }
        let a = &app.agents[i];
        assert!(a.messages.iter().any(|m| m.text == "Repo contains docs, sdk, and examples directories."));
        assert!(a.messages.iter().any(|m| m.kind == MsgKind::ToolCall && m.text.contains("hello.md")));
        assert_eq!(a.context_used, 26_010);
        assert_eq!(a.engine_session.as_deref(), Some("0199a213-81c0-7800-8aa1-bbab2a035a53"));
        let args = std::fs::read_to_string(dir.join("codex-args.txt")).unwrap();
        assert!(args.contains("--sandbox\nread-only"), "{args}");
        assert!(args.contains("resume\n0199a213-81c0-7800-8aa1-bbab2a035a53\n-"), "{args}");
        let prompt = std::fs::read_to_string(dir.join("codex-prompt.txt")).unwrap();
        assert_eq!(prompt, "List the files 1");
    }

    #[test]
    fn a_run_interrupted_by_quitting_is_picked_up_once_then_waits_for_resume() {
        let mut app = App::demo();
        let mut a = make_agent(77, "Rook", "rook", "Helper", Provider::Claude, Reasoning::Standard, 0, 1);
        a.session = SessionState::Working;
        a.engine_session = Some("s-1".into());
        a.queue.push(QueueItem { id: 5, text: "Draft the plan".into(), state: QueueState::Running, added: "09:00".into(), ..Default::default() });
        app.agents = vec![a];
        app.selected = 0;
        let json = crate::persist::snapshot_json(&app);
        let mut b = App::demo();
        crate::persist::apply_json(&mut b, &json);
        // picked up by itself, in the same conversation, told to carry on
        assert!(b.agents[0].session == SessionState::Working);
        assert!(b.agents[0].queue[0].state == QueueState::Waiting && b.agents[0].queue[0].resumed == 1);
        assert_eq!(b.agents[0].engine_session.as_deref(), Some("s-1"));
        assert!(b.agents[0].prompts[&5].starts_with(crate::persist::PICK_UP) && b.agents[0].prompts[&5].ends_with("Draft the plan"));
        assert!(b.agents[0].messages.iter().any(|m| m.text.contains("picks the job up again")));
        // closed again while it ran: now it waits for the person
        b.agents[0].queue[0].state = QueueState::Running;
        let json = crate::persist::snapshot_json(&b);
        let mut c = App::demo();
        crate::persist::apply_json(&mut c, &json);
        assert!(c.agents[0].session == SessionState::Paused);
        assert!(c.agents[0].queue[0].state == QueueState::Waiting);
        c.poll_engines();
        assert!(!c.engines_busy());
    }

    #[test]
    fn a_room_turn_cut_off_by_quitting_is_still_owed_after_a_restart() {
        let mut app = App::demo();
        let mut a = make_agent(77, "Rook", "rook", "Helper", Provider::Claude, Reasoning::Standard, 0, 1);
        a.session = SessionState::Working;
        a.queue.push(QueueItem { id: 5, text: "Where do we launch?".into(), state: QueueState::Running, added: "09:00".into(), ..Default::default() });
        app.agents = vec![a];
        let ci = app.new_room("launch", "", vec![77]).unwrap();
        let cid = app.channels[ci].id;
        app.channels[ci].round_text = "Where do we launch?".into();
        app.room_jobs.insert(5, (cid, 77));
        let json = crate::persist::snapshot_json(&app);
        let mut b = App::demo();
        crate::persist::apply_json(&mut b, &json);
        assert_eq!(b.room_jobs.get(&5), Some(&(cid, 77)));
        b.tick_rooms();
        let ci = b.channels.iter().position(|c| c.id == cid).unwrap();
        let notes: Vec<String> = b.channels[ci].messages.iter().map(|m| m.text.clone()).collect();
        assert!(!notes.iter().any(|t| t.contains("The room stopped")), "{notes:?}");
        assert!(notes.iter().any(|t| t.contains("Rook: Rookery was closed while this was running")), "{notes:?}");
    }
}
