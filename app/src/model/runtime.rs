//! The clock: what happens every tick (caps, routines, queues, runs).

use super::*;

impl App {
    // ------------------------------------------------------------ runtime

    pub fn tick_time(&mut self, dt: f32) {
        self.tick_caps();
        self.tick_limits();
        self.poll_engines();
        self.tick_flows();
        self.tick_routines();
        self.tick_triggers(dt);
        self.tick_flow_versions(dt);
        self.tick_rooms();
        self.poll_bridge();
        self.poll_catalog();
        self.tick_mail();
        self.tick_talk();
        self.tick_discussions();
        self.poll_review();
        self.poll_lessons();
        self.tick_browser();
        self.poll_auth();
        self.poll_addons();
        self.poll_pages();
        self.poll_teaching();
        self.poll_buttons();
        self.acc += dt;
        if let Some((_, t)) = &mut self.toast {
            *t += dt;
        }
        if self.acc < 0.45 {
            return;
        }
        self.acc = 0.0;
        self.tick_reviews();
        self.tick_projects();
        self.tick_shifts();
        self.tick += 1;
        if let Some((_, t)) = &self.toast {
            if *t > 3.2 {
                self.toast = None;
            }
        }

        let mut r = self.rand;
        let roll = lcg(&mut r);
        self.rand = r;

        let n = self.agents.len();
        for i in 0..n {
            if self.agents[i].provider.is_real() || !self.show_placeholders {
                continue;
            }
            let mut made_message: Option<String> = None;
            let mut finished_item: Option<QueueItem> = None;
            {
                let a = &mut self.agents[i];
                if a.session == SessionState::Working && !a.queue_paused {
                    a.work_ticks += 1;
                    if let Some(running) = a.queue.iter_mut().find(|q| q.state == QueueState::Running) {
                        if a.work_ticks > 4 {
                            running.state = QueueState::Done;
                            running.ended = crate::mail::now_secs();
                            finished_item = Some(running.clone());
                        }
                    } else if let Some(next) = a.queue.iter_mut().find(|q| q.state == QueueState::Waiting) {
                        next.state = QueueState::Running;
                        a.work_ticks = 0;
                    } else if a.work_ticks > 6 {
                        // idle-ish: occasionally send a note
                        if (roll >> (i as u64)) % 5 == 0 {
                            made_message = Some(scripted_note(a));
                        }
                        a.work_ticks = 0;
                    }
                }
            }

            if let Some(done) = finished_item {
                let reply = {
                    let a = &self.agents[i];
                    scripted_reply(a, &done.text)
                };
                let wide = self.agents[i].window();
                let cost = 380 + (reply.len() as u32 % 300);
                self.seed_counter += 3;
                let id = self.seed_counter;
                let id2 = self.seed_counter + 1;
                let t = self.now_label();
                let name = self.app_name.clone();

                let a = &mut self.agents[i];
                a.context_used = (a.context_used + cost).min(wide);
                a.turns += 1;
                let aname = a.name.clone();
                a.messages.push(Message {
                    id,
                    speaker: Speaker::Agent,
                    who: aname.clone(),
                    text: reply,
                    kind: MsgKind::Text,
                    time: t.clone(),
                    delivered: true,
                    attachments: Vec::new(),
                });
                if a.auto_compact && compaction_due(a).is_ok() {
                    // In order: full enough, then grown enough. Compaction is instant
                    // here, so there is no pending state to track.
                    let before = a.context_used;
                    a.context_used = (wide as f32 * COMPACT_SHARE_AFTER) as u32;
                    a.last_compacted = Some(a.context_used);
                    a.compacted += 1;
                    let after = a.context_used.min(before);
                    a.messages.push(Message {
                        id: id2,
                        speaker: Speaker::System,
                        who: name,
                        text: format!(
                            "Auto-compacted before {aname} ran out of window: {} to {} tokens. The last three turns are kept word for word; older ones are summarised.",
                            fmt_k(before),
                            fmt_k(after)
                        ),
                        kind: MsgKind::Compacted,
                        time: t,
                        delivered: true,
                        attachments: Vec::new(),
                    });
                }
                if self.selected != i {
                    self.agents[i].unread += 1;
                }
            }

            if let Some(text) = made_message {
                self.seed_counter += 2;
                let id = self.seed_counter;
                let t = self.now_label();
                let a = &mut self.agents[i];
                let aname = a.name.clone();
                a.messages.push(Message {
                    id,
                    speaker: Speaker::Agent,
                    who: aname,
                    text,
                    kind: MsgKind::Note,
                    time: t,
                    delivered: true,
                    attachments: Vec::new(),
                });
                if self.selected != i {
                    self.agents[i].unread += 1;
                }
            }
        }

        // The browser's bot log keeps moving while an agent works the page.
        if self.show_placeholders && self.tick % 3 == 0 {
            let n = self.browser.steps.len();
            let cyc = self.browser.step_cycle % 4;
            self.browser.step_cycle += 1;
            self.browser.steps.push(match cyc {
                0 => BotStep {
                    agent: "Quill".into(),
                    action: "Scrolled to".into(),
                    detail: "#partial-indexes".into(),
                    ok: true,
                    time: format!("09:36:{:02}", 30 + (n % 25)),
                },
                1 => BotStep {
                    agent: "Quill".into(),
                    action: "Copied snippet".into(),
                    detail: "CREATE INDEX CONCURRENTLY \u{2026}".into(),
                    ok: true,
                    time: format!("09:36:{:02}", 32 + (n % 25)),
                },
                2 => BotStep {
                    agent: "Wren".into(),
                    action: "Waited for".into(),
                    detail: "network to settle (1.2 s)".into(),
                    ok: true,
                    time: format!("09:36:{:02}", 34 + (n % 25)),
                },
                _ => BotStep {
                    agent: "Bell".into(),
                    action: "Refused script".into(),
                    detail: "inline script on a page Quill controls".into(),
                    ok: false,
                    time: format!("09:36:{:02}", 36 + (n % 25)),
                },
            });
            if self.browser.steps.len() > 40 {
                self.browser.steps.remove(0);
            }
        }

        // Peer chatter in the shared channel (scripted demo only).
        if self.show_placeholders && self.tick % 7 == 0 {
            self.seed_counter += 1;
            let id = self.seed_counter;
            let t = self.now_label();
            if let Some(ch) = self.channels.get_mut(0) {
                if !ch.archived {
                    let names = ["Quill", "Marrow", "Pike"];
                    let lines = [
                        "Row counts on the scratch copy: 41,208 orders, 0 orphans.",
                        "Holding the paragraph until you say go.",
                        "Queue depth 1. Nothing stuck.",
                    ];
                    let k = (self.tick / 7) as usize % 3;
                    ch.messages.push(Message {
                        id,
                        speaker: Speaker::Peer,
                        who: names[k].into(),
                        text: lines[k].into(),
                        kind: MsgKind::Text,
                        time: t,
                        delivered: true,
                        attachments: Vec::new(),
                    });
                    if ch.messages.len() > 30 {
                        ch.messages.remove(0);
                    }
                    ch.unread += 1;
                }
            }
        }

        // Bound the in-memory thread length so a long session does not grow
        // without limit.
        for a in &mut self.agents {
            if a.messages.len() > MAX_THREAD_MESSAGES {
                let drop = a.messages.len() - MAX_THREAD_MESSAGES;
                a.messages.drain(0..drop);
            }
            // Keep only the last few finished jobs.
            let done = a.queue.iter().filter(|q| q.state == QueueState::Done).count();
            if done > MAX_DONE_JOBS {
                let mut extra = done - MAX_DONE_JOBS;
                a.queue.retain(|q| {
                    if extra > 0 && q.state == QueueState::Done {
                        extra -= 1;
                        false
                    } else {
                        true
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod automation_tests {
    use super::*;
    use crate::providers::Provider;

    #[test]
    fn a_due_routine_sends_its_task_once_and_plans_the_next() {
        use crate::routines::*;
        let mut a = App::demo();
        a.agents[0].provider = Provider::Claude;
        a.agents[0].session = SessionState::Working;
        let agent = a.agents[0].id;
        let mut r = Routine::blank(900, agent);
        r.name = "Morning sweep".into();
        r.task = "Tidy the inbox".into();
        r.when = When { repeat: Repeat::EveryMinutes(10), hour: 0, minute: 0 };
        a.save_routine(r);
        let due = a.routines[0].next_due;
        assert!(due > now());
        let before = a.agents[0].queue.len();
        a.tick_routines_at(due - 1);
        assert_eq!(a.agents[0].queue.len(), before, "not yet");
        a.tick_routines_at(due);
        assert_eq!(a.agents[0].queue.len(), before + 1);
        let q = a.agents[0].queue.last().unwrap().id;
        assert_eq!(a.agents[0].prompts.get(&q).map(String::as_str), Some("Tidy the inbox"));
        assert!(a.routines[0].last_ok && a.routines[0].last_run.contains("sent to"));
        assert_eq!(a.routines[0].next_due, due + 600);
        a.tick_routines_at(due + 5);
        assert_eq!(a.agents[0].queue.len(), before + 1, "fires once");
        // turned off: never fires
        a.set_routine_enabled(900, false);
        a.tick_routines_at(due + 10_000);
        assert_eq!(a.agents[0].queue.len(), before + 1);
    }

    #[test]
    fn a_routine_says_why_it_didnt_run() {
        let mut a = App::demo();
        let mut r = Routine::blank(901, a.agents[0].id); // a scripted stand-in
        r.name = "Stand-in".into();
        a.save_routine(r);
        a.run_routine(901);
        assert!(!a.routines[0].last_ok);
        assert!(a.routines[0].last_run.contains("didn't run"), "{}", a.routines[0].last_run);
        let mut w = Routine::blank(902, 0);
        w.flow_id = Some(77);
        a.save_routine(w);
        a.run_routine(902);
        assert!(a.routines[1].last_run.contains("workflow was deleted"));
    }

    #[test]
    fn a_routine_can_start_a_workflow_with_its_text() {
        let mut a = App::demo();
        a.agents[0].provider = Provider::Claude;
        let agent = a.agents[0].id;
        a.flows = vec![crate::flow::Flow::starter(5, "Digest", Some(agent))];
        let mut r = Routine::blank(903, 0);
        r.flow_id = Some(5);
        r.task = "today's news".into();
        a.save_routine(r);
        a.run_routine(903);
        assert!(a.routines[0].last_ok, "{}", a.routines[0].last_run);
        let run = &a.flows[0].runs[0];
        assert_eq!(run.step(1).unwrap().output, "today's news");
        // a second start while it runs is refused
        a.run_routine(903);
        assert!(a.routines[0].last_run.contains("still running"));
    }

    #[test]
    fn a_fresh_install_has_no_demo_content() {
        let a = App::new();
        assert!(a.agents.is_empty() && a.channels.is_empty() && a.routines.is_empty());
        assert!(a.browser.tabs.is_empty() && a.library.is_empty());
        assert_eq!(a.running_count(), 0);
        assert_eq!(a.total_waiting(), 0);
    }

    #[test]
    fn demo_agents_leave_an_old_save_but_real_ones_stay() {
        let mut a = App::demo();
        a.agents[1].provider = Provider::Claude;
        let keep = a.agents[1].id;
        let n = a.remove_stand_ins();
        assert_eq!(n, 6);
        assert_eq!(a.agents.len(), 1);
        assert_eq!(a.agents[0].id, keep);
        assert!(a.channels.iter().all(|c| c.members.iter().all(|m| *m == keep)));
    }

    #[test]
    fn a_routine_never_unpauses_an_agent() {
        let mut a = App::demo();
        a.agents[0].provider = Provider::Claude;
        a.agents[0].session = SessionState::Paused;
        let mut r = Routine::blank(905, a.agents[0].id);
        r.name = "x".into();
        r.task = "do it".into();
        a.save_routine(r);
        a.run_routine(905);
        assert!(a.agents[0].session == SessionState::Paused);
        assert!(a.agents[0].queue.last().unwrap().state == QueueState::Waiting);
        assert!(a.routines[0].last_run.contains("paused"), "{}", a.routines[0].last_run);
    }

    #[test]
    fn finished_jobs_are_trimmed_and_times_are_real() {
        let mut a = App::demo();
        for i in 0..50 {
            a.agents[0].queue.push(QueueItem { id: 10_000 + i, text: "x".into(), state: QueueState::Done, added: String::new(), ..Default::default() });
        }
        a.show_placeholders = false;
        a.tick_time(0.5);
        let done = a.agents[0].queue.iter().filter(|q| q.state == QueueState::Done).count();
        assert_eq!(done, MAX_DONE_JOBS);
        let t = crate::routines::local(crate::routines::now());
        assert_eq!(a.now_label(), format!("{:02}:{:02}", t.hour, t.min));
    }

    #[test]
    fn a_restart_takes_the_stopped_workflow_job_out_of_the_queue() {
        use crate::flow::*;
        let mut a = App::demo();
        a.agents[0].provider = Provider::Claude;
        a.agents[0].session = SessionState::Ready;
        a.agents[0].queue.clear();
        let agent = a.agents[0].id;
        a.flows = vec![Flow::starter(1, "T", Some(agent))];
        a.start_flow(0, "go").unwrap();
        assert_eq!(a.agents[0].queue.len(), 1);
        let json = crate::persist::snapshot_json(&a);
        let mut b = App::demo();
        crate::persist::apply_json(&mut b, &json);
        assert!(b.agents.iter().find(|x| x.id == agent).unwrap().queue.is_empty());
        assert!(b.flows[0].runs[0].step(2).unwrap().state == StepState::Stopped);
        assert!(b.next_wake().is_none() || b.routines.iter().any(|r| r.enabled));
    }

    #[test]
    fn old_routines_come_back_turned_off() {
        let mut a = App::demo();
        let mut r = Routine::blank(904, 1);
        r.timed = false;
        r.schedule = "Every Friday at 17:00".into();
        r.enabled = true;
        a.routines.push(r);
        a.upgrade_routines();
        assert!(!a.routines[0].enabled);
        assert_eq!(a.routines[0].when.repeat, crate::routines::Repeat::Weekly(5));
        assert_eq!(a.routines[0].next_due, 0);
    }

    #[test]
    fn a_side_thread_is_added() {
        let mut a = App::demo();
        let before = a.agents[0].threads.len();
        a.start_side_thread(0);
        assert_eq!(a.agents[0].threads.len(), before + 1);
    }
}
