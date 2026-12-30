// Rookery — routines on a real clock.
//
// A routine starts an agent task or a workflow at set times. Routines fire
// while Rookery is open, and also while it's closed when the person turns on
// the background helper (helper.rs). A time missed (closed with the helper
// off, or the Mac asleep) is skipped, never made up later, so opening the
// app never sets off a burst of runs.

use serde::{Deserialize, Serialize};

use crate::model::App;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Repeat {
    /// Every n minutes, counted from when it was turned on or last ran.
    EveryMinutes(u32),
    /// Every hour, at `minute` past.
    Hourly,
    Daily,
    Weekdays,
    /// One day a week: 0 is Sunday, 6 Saturday.
    Weekly(u8),
    /// The first of each month.
    Monthly,
}

pub const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
pub const MIN_EVERY: u32 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct When {
    pub repeat: Repeat,
    pub hour: u8,
    pub minute: u8,
}

impl Default for When {
    fn default() -> When {
        When { repeat: Repeat::Daily, hour: 9, minute: 0 }
    }
}

impl When {
    pub fn label(&self) -> String {
        let t = format!("{:02}:{:02}", self.hour, self.minute);
        match self.repeat {
            Repeat::EveryMinutes(n) if n % 60 == 0 => {
                if n == 60 {
                    "Every hour".into()
                } else {
                    format!("Every {} hours", n / 60)
                }
            }
            Repeat::EveryMinutes(n) => format!("Every {n} minutes"),
            Repeat::Hourly => format!("Every hour at :{:02}", self.minute),
            Repeat::Daily => format!("Every day at {t}"),
            Repeat::Weekdays => format!("Weekdays at {t}"),
            Repeat::Weekly(d) => format!("{}s at {t}", DAYS[(d as usize) % 7]),
            Repeat::Monthly => format!("The 1st of each month at {t}"),
        }
    }

    /// The first time after `now` (unix seconds) this fires. `last` is when it
    /// last ran or was turned on, which only "every n minutes" uses.
    pub fn next_after(&self, now: i64, last: i64) -> i64 {
        match self.repeat {
            Repeat::EveryMinutes(n) => {
                let step = (n.max(MIN_EVERY) as i64) * 60;
                let mut t = if last > 0 { last + step } else { now + step };
                if t <= now {
                    // skip the times missed while closed
                    t += ((now - t) / step + 1) * step;
                }
                t
            }
            Repeat::Hourly => {
                let tm = local(now);
                let mut t = now - (tm.min as i64) * 60 - tm.sec as i64 + self.minute as i64 * 60;
                while t <= now {
                    t += 3600;
                }
                t
            }
            _ => {
                let tm = local(now);
                for d in 0..400 {
                    let t = make_local(tm.year, tm.mon, tm.mday + d, self.hour as i32, self.minute as i32);
                    if t <= now {
                        continue;
                    }
                    let at = local(t);
                    let ok = match self.repeat {
                        Repeat::Daily => true,
                        Repeat::Weekdays => (1..=5).contains(&at.wday),
                        Repeat::Weekly(day) => at.wday == day as i32 % 7,
                        Repeat::Monthly => at.mday == 1,
                        _ => true,
                    };
                    if ok {
                        return t;
                    }
                }
                now + 86_400
            }
        }
    }

    /// Read the old free-text schedules ("Every weekday at 09:00").
    pub fn parse_legacy(s: &str) -> When {
        let l = s.to_lowercase();
        let (hour, minute) = l
            .split_whitespace()
            .find_map(|w| {
                let (h, m) = w.split_once(':')?;
                Some((h.parse::<u8>().ok()?.min(23), m.trim_end_matches('.').parse::<u8>().ok()?.min(59)))
            })
            .unwrap_or((9, 0));
        let repeat = if l.contains("minute") {
            let n = l.split_whitespace().find_map(|w| w.parse::<u32>().ok()).unwrap_or(60);
            Repeat::EveryMinutes(n.max(MIN_EVERY))
        } else if l.contains("hour") {
            Repeat::EveryMinutes(60)
        } else if l.contains("weekday") {
            Repeat::Weekdays
        } else if l.contains("first of") || l.contains("month") {
            Repeat::Monthly
        } else if let Some(d) = DAYS.iter().position(|d| l.contains(&d.to_lowercase())) {
            Repeat::Weekly(d as u8)
        } else {
            Repeat::Daily
        };
        When { repeat, hour, minute }
    }
}

// ------------------------------------------------------------------ local time

pub struct LocalTm {
    pub year: i32,
    pub mon: i32,
    pub mday: i32,
    pub hour: i32,
    pub min: i32,
    pub sec: i32,
    pub wday: i32,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(unix)]
pub fn local(t: i64) -> LocalTm {
    let tt = t as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&tt, &mut tm) };
    LocalTm { year: tm.tm_year, mon: tm.tm_mon, mday: tm.tm_mday, hour: tm.tm_hour, min: tm.tm_min, sec: tm.tm_sec, wday: tm.tm_wday }
}

/// A local date and time to unix seconds. Days past the month's end roll over.
#[cfg(unix)]
pub fn make_local(year: i32, mon: i32, mday: i32, hour: i32, min: i32) -> i64 {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = year;
    tm.tm_mon = mon;
    tm.tm_mday = mday;
    tm.tm_hour = hour;
    tm.tm_min = min;
    tm.tm_isdst = -1;
    unsafe { libc::mktime(&mut tm) as i64 }
}

/// "today 09:00", "tomorrow 08:30", "Fri 17:00", "3 Jan 12:00".
pub fn label(t: i64, now: i64) -> String {
    let a = local(t);
    let n = local(now);
    let hm = format!("{:02}:{:02}", a.hour, a.min);
    let day_of = |x: &LocalTm| make_local(x.year, x.mon, x.mday, 12, 0) / 86_400;
    let diff = day_of(&a) - day_of(&n);
    const MON: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    match diff {
        0 => format!("today {hm}"),
        1 => format!("tomorrow {hm}"),
        -1 => format!("yesterday {hm}"),
        2..=6 | -6..=-2 => format!("{} {hm}", &DAYS[(a.wday as usize) % 7][..3]),
        _ => format!("{} {} {hm}", a.mday, MON[(a.mon as usize) % 12]),
    }
}

// ------------------------------------------------------------------ firing

impl App {
    /// Work out when each routine fires next. Called after loading and after
    /// any edit; a time already past is skipped, not run.
    pub fn plan_routines(&mut self) {
        let t = now();
        for r in &mut self.routines {
            if r.enabled && r.on == crate::triggers::Trigger::Time {
                if r.next_due <= t {
                    r.next_due = r.when.next_after(t, r.last_at);
                }
            } else {
                r.next_due = 0;
            }
        }
    }

    /// How long until something needs a frame: a routine coming due or an
    /// open workflow run. None when nothing is waiting on the clock.
    pub fn next_wake(&self) -> Option<std::time::Duration> {
        let t = now();
        let due = self.routines.iter().filter(|r| r.enabled && r.next_due > 0).map(|r| r.next_due).min();
        let mut wait = due.map(|d| (d - t).clamp(1, 30) as u64);
        // a job waiting for a usage limit, once its time comes
        if let Some(d) = self.agents.iter().flat_map(|a| &a.queue).filter(|q| q.limit_until > 0 && q.state == crate::model::QueueState::Waiting).map(|q| (q.limit_until - t).clamp(1, 30) as u64).min() {
            wait = Some(wait.map_or(d, |w| w.min(d)));
        }
        if self.flows.iter().any(|f| f.running()) {
            wait = Some(wait.map_or(1, |w| w.min(1)));
        }
        wait.map(std::time::Duration::from_secs)
    }

    /// Fire the routines that are due. Cheap enough to call every frame.
    pub fn tick_routines(&mut self) {
        self.tick_routines_at(now());
    }

    pub fn tick_routines_at(&mut self, t: i64) {
        let due: Vec<u64> = self
            .routines
            .iter()
            .filter(|r| r.enabled && r.on == crate::triggers::Trigger::Time && r.next_due > 0 && r.next_due <= t)
            .map(|r| r.id)
            .collect();
        for id in due {
            self.fire_routine(id, t);
            if let Some(r) = self.routines.iter_mut().find(|r| r.id == id) {
                r.next_due = r.when.next_after(t, r.last_at);
            }
        }
    }

    /// Run a routine now: on its schedule, or by hand from "Run now".
    pub fn run_routine(&mut self, id: u64) {
        self.fire_routine(id, now());
        let t = now();
        if let Some(r) = self.routines.iter_mut().find(|r| r.id == id) {
            if r.enabled && matches!(r.when.repeat, Repeat::EveryMinutes(_)) {
                r.next_due = r.when.next_after(t, r.last_at);
            }
        }
    }

    fn fire_routine(&mut self, id: u64, t: i64) {
        let Some(r) = self.routines.iter().find(|r| r.id == id).cloned() else { return };
        let result: Result<String, String> = if let Some(pid) = r.page_id {
            self.refresh_page(pid, true).map(|w| format!("page refreshed: {w}"))
        } else { match r.flow_id {
            Some(fid) => match self.flows.iter().position(|f| f.id == fid) {
                None => Err("its workflow was deleted".into()),
                Some(fi) if self.flows[fi].running() => Err("the workflow was still running".into()),
                Some(fi) => self
                    .start_flow(fi, &r.task)
                    .map(|_| format!("started \u{201c}{}\u{201d}", self.flows[fi].name))
                    .map_err(|why| why.first().cloned().unwrap_or_default()),
            },
            None => {
                let task = if r.task.trim().is_empty() { r.name.clone() } else { r.task.clone() };
                let (name, held) = self
                    .agent_by_id(r.agent_id)
                    .map(|a| (a.name.clone(), matches!(a.session, crate::model::SessionState::Paused | crate::model::SessionState::Stopped)))
                    .unwrap_or_default();
                let at_limit = self.agents.iter().position(|a| a.id == r.agent_id).is_some_and(|i| self.is_held(i) || self.over_limit(i).is_some());
                self.enqueue_task(r.agent_id, &task, &format!("Routine \u{00b7} {}", r.name)).map(|_| {
                    if at_limit {
                        format!("{} ({name} reached today's limit; the job waits in its queue)", crate::cap::HELD)
                    } else if held {
                        format!("queued; {name} is paused, so it waits for you to resume")
                    } else {
                        format!("sent to {name}")
                    }
                })
            }
        } };
        let stamp = label(t, t);
        let (line, ok) = match result {
            Ok(what) => (format!("{stamp}, {what}"), true),
            Err(why) => (format!("{stamp}, didn't run: {why}"), false),
        };
        if let Some(r) = self.routines.iter_mut().find(|r| r.id == id) {
            r.last_run = line;
            r.last_ok = ok;
            r.last_at = t;
        }
        self.say(if ok {
            format!("Routine \u{201c}{}\u{201d} ran", r.name)
        } else {
            format!("Routine \u{201c}{}\u{201d} didn't run", r.name)
        });
    }

    pub fn save_routine(&mut self, mut r: crate::model::Routine) {
        if let Repeat::EveryMinutes(n) = r.when.repeat {
            r.when.repeat = Repeat::EveryMinutes(n.max(MIN_EVERY));
        }
        r.next_due = 0;
        if r.last_at == 0 || !matches!(r.when.repeat, Repeat::EveryMinutes(_)) {
            r.last_at = 0;
        }
        match self.routines.iter_mut().find(|x| x.id == r.id) {
            Some(x) => *x = r,
            None => self.routines.push(r),
        }
        self.plan_routines();
    }

    pub fn delete_routine(&mut self, id: u64) {
        self.routines.retain(|r| r.id != id);
    }

    pub fn set_routine_enabled(&mut self, id: u64, on: bool) {
        if let Some(r) = self.routines.iter_mut().find(|r| r.id == id) {
            r.enabled = on;
            r.next_due = 0;
            if on {
                // "every n minutes" counts from now, not from a run long ago
                r.last_at = 0;
            }
        }
        self.plan_routines();
    }

    /// Old routines (free-text times, before they really ran) come back
    /// turned off, so an upgrade never starts work you didn't set up.
    pub fn upgrade_routines(&mut self) {
        for r in &mut self.routines {
            if !r.timed {
                r.when = When::parse_legacy(&r.schedule);
                r.timed = true;
                r.enabled = false;
                r.last_run = String::new();
            }
        }
        self.plan_routines();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_times_land_on_the_right_day_and_minute() {
        let base = make_local(126, 11, 13, 5, 13); // Sun 13 Dec 2026 05:13
        assert_eq!(local(base).wday, 0);
        let daily = When { repeat: Repeat::Daily, hour: 9, minute: 0 };
        let t = daily.next_after(base, 0);
        let tm = local(t);
        assert_eq!((tm.mday, tm.hour, tm.min), (13, 9, 0));
        let wd = When { repeat: Repeat::Weekdays, hour: 9, minute: 0 };
        assert_eq!(local(wd.next_after(base, 0)).mday, 14);
        let fri = When { repeat: Repeat::Weekly(5), hour: 17, minute: 0 };
        assert_eq!(local(fri.next_after(base, 0)).mday, 18);
        let m = When { repeat: Repeat::Monthly, hour: 12, minute: 0 };
        let tm = local(m.next_after(base, 0));
        assert_eq!((tm.mon, tm.mday), (0, 1));
        let h = When { repeat: Repeat::Hourly, hour: 0, minute: 30 };
        let tm = local(h.next_after(base, 0));
        assert_eq!((tm.hour, tm.min), (5, 30));
        // already past today: tomorrow
        let early = When { repeat: Repeat::Daily, hour: 5, minute: 0 };
        assert_eq!(local(early.next_after(base, 0)).mday, 14);
    }

    #[test]
    fn every_n_minutes_skips_missed_times_instead_of_catching_up() {
        let w = When { repeat: Repeat::EveryMinutes(10), hour: 0, minute: 0 };
        assert_eq!(w.next_after(1000, 0), 1600);
        assert_eq!(w.next_after(1000, 900), 1500);
        // last ran long ago: the next is in the future, once
        let n = w.next_after(100_000, 1000);
        assert!(n > 100_000 && n <= 100_600);
        let tiny = When { repeat: Repeat::EveryMinutes(1), hour: 0, minute: 0 };
        assert_eq!(tiny.next_after(0, 0), 300, "at least five minutes apart");
    }

    #[test]
    fn old_text_schedules_are_understood() {
        assert_eq!(When::parse_legacy("Every weekday at 09:00").repeat, Repeat::Weekdays);
        assert_eq!(When::parse_legacy("Every Friday at 17:00"), When { repeat: Repeat::Weekly(5), hour: 17, minute: 0 });
        assert_eq!(When::parse_legacy("Every 10 minutes").repeat, Repeat::EveryMinutes(10));
        assert_eq!(When::parse_legacy("First of the month at 12:00").repeat, Repeat::Monthly);
        assert_eq!(When::parse_legacy("Every day at 08:30"), When { repeat: Repeat::Daily, hour: 8, minute: 30 });
        assert_eq!(When::parse_legacy("Every hour").repeat, Repeat::EveryMinutes(60));
    }
}
