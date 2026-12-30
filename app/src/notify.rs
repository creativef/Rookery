// Rookery — Mac notifications.
//
// Real banners in Notification Centre. Run as Rookery.app (see
// scripts/make-app.sh) they go through UNUserNotificationCenter, and a click
// opens the exact chat, room or approval card. Run as the bare binary, which
// macOS won't let use that, they fall back to `osascript` (no click-through).
// The person picks which events earn one in Settings > Notifications, can
// mute any agent, and by default only hears about things while Rookery is in
// the background.

use serde::{Deserialize, Serialize};

use crate::model::App;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// An agent is waiting for an Allow on an approval card.
    Approval,
    /// A job finished.
    Finished,
    /// A job stopped with an error.
    Failed,
    /// A reply landed in a room.
    Room,
    /// An agent is near or at its daily spending limit.
    Limit,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Prefs {
    #[serde(default = "yes")]
    pub approvals: bool,
    #[serde(default = "yes")]
    pub finished: bool,
    #[serde(default = "yes")]
    pub failed: bool,
    #[serde(default = "yes")]
    pub rooms: bool,
    #[serde(default = "yes")]
    pub limits: bool,
    /// Only while Rookery isn't the front window.
    #[serde(default = "yes")]
    pub only_away: bool,
    #[serde(default = "yes")]
    pub sound: bool,
}

fn yes() -> bool {
    true
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { approvals: true, finished: true, failed: true, rooms: true, limits: true, only_away: true, sound: true }
    }
}

impl Prefs {
    pub fn wants(&self, kind: Kind) -> bool {
        match kind {
            Kind::Approval => self.approvals,
            Kind::Finished => self.finished,
            Kind::Failed => self.failed,
            Kind::Room => self.rooms,
            Kind::Limit => self.limits,
        }
    }
}

/// Where a click on a banner takes you.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// An agent's chat (by agent id).
    Agent(u64),
    /// An agent's chat with its approval or question card on top.
    Card(u64),
    /// A room (by room id).
    Room(u64),
    /// A project (projects.rs).
    Project(u64),
}

impl Target {
    /// The banner's identifier carries the target: "rookery|room|7|42".
    pub fn id(self, n: u64) -> String {
        let (k, id) = match self {
            Target::Agent(i) => ("agent", i),
            Target::Card(i) => ("card", i),
            Target::Room(i) => ("room", i),
            Target::Project(i) => ("project", i),
        };
        format!("rookery|{k}|{id}|{n}")
    }

    pub fn parse(s: &str) -> Option<Target> {
        let mut p = s.split('|');
        if p.next()? != "rookery" {
            return None;
        }
        let k = p.next()?;
        let id: u64 = p.next()?.parse().ok()?;
        match k {
            "agent" => Some(Target::Agent(id)),
            "card" => Some(Target::Card(id)),
            "room" => Some(Target::Room(id)),
            "project" => Some(Target::Project(id)),
            _ => None,
        }
    }
}

/// One banner, as posted. Kept (the last few) so Settings can show them and
/// tests can check them.
#[derive(Clone, Debug, PartialEq)]
pub struct Sent {
    pub title: String,
    pub body: String,
    pub target: Option<Target>,
}

const KEEP: usize = 20;

impl App {
    /// Post a banner if the person wants this kind, the agent isn't muted,
    /// and (by default) Rookery isn't in front. `agent` is an index.
    pub fn notice(&mut self, kind: Kind, agent: Option<usize>, title: String, body: &str) {
        // a click opens that agent's chat; an approval, the card in it
        let target = agent.and_then(|i| self.agents.get(i)).map(|a| if kind == Kind::Approval { Target::Card(a.id) } else { Target::Agent(a.id) });
        self.notice_to(kind, agent, target, title, body);
    }

    /// The same, with where a click should go.
    pub fn notice_to(&mut self, kind: Kind, agent: Option<usize>, target: Option<Target>, title: String, body: &str) {
        if !self.notices.wants(kind) {
            return;
        }
        if let Some(i) = agent {
            if !self.agents.get(i).map(|a| a.notify).unwrap_or(true) {
                return;
            }
        }
        if self.notices.only_away && self.focused {
            return;
        }
        self.post(title, body, target);
    }

    /// Post without any of the checks: the "Send a test" button.
    pub fn post_banner(&mut self, title: String, body: &str) {
        self.post(title, body, None);
    }

    fn post(&mut self, title: String, body: &str, target: Option<Target>) {
        let body: String = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(180).collect();
        self.seed_counter += 1;
        show(&title, &body, self.notices.sound, target.map(|t| t.id(self.seed_counter)));
        self.banners.push(Sent { title, body, target });
        if self.banners.len() > KEEP {
            self.banners.remove(0);
        }
    }
}

/// Open what a banner points at, as if the person had clicked there.
pub fn open(app: &mut App, t: Target) {
    use crate::model::Tab_;
    match t {
        Target::Agent(id) | Target::Card(id) => {
            // into that agent's own page, its chat (where the card is)
            if let Some(i) = app.agents.iter().position(|a| a.id == id) {
                crate::home::step_in(app, i);
            }
        }
        Target::Project(id) => crate::projects_ui::open(app, id),
        Target::Room(id) => {
            if let Some(i) = app.channels.iter().position(|r| r.id == id) {
                app.selected_channel = i;
                app.tab = Tab_::Channels;
                app.house.room_list = false;
                app.house.in_agent = false;
                app.house.about = false;
                app.house.watch = false;
                app.channels[i].unread = 0;
            }
        }
    }
}

/// At launch, before the window: be ready for the banner click that may
/// have started Rookery.
pub fn listen() {
    #[cfg(all(target_os = "macos", not(test)))]
    native::listen();
}

/// Once a frame: follow any banner the person clicked, and bring the
/// window forward.
pub fn route_clicks(ctx: &egui::Context, app: &mut App) {
    #[cfg(all(target_os = "macos", not(test)))]
    {
        native::remember(ctx);
        for id in native::take_clicks() {
            if let Some(t) = Target::parse(&id) {
                open(app, t);
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
    }
    let _ = (ctx, app);
}

/// Hand the banner to macOS: through Notification Centre's own API when
/// Rookery runs as an app, so a click comes back to us.
#[cfg(all(target_os = "macos", not(test)))]
fn show(title: &str, body: &str, sound: bool, id: Option<String>) {
    if native::in_bundle() {
        native::post(title, body, sound, &id.unwrap_or_else(|| format!("rookery|none|0|{}", crate::routines::now())));
        return;
    }
    osascript(title, body, sound);
}

/// The fallback for the bare binary. Title and body go in as arguments,
/// never as script text, so nothing in them can change what the script does.
#[cfg(all(target_os = "macos", not(test)))]
fn osascript(title: &str, body: &str, sound: bool) {
    let script = if sound {
        "on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv) sound name \"Glass\"\nend run"
    } else {
        "on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv)\nend run"
    };
    let _ = std::process::Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .arg(title)
        .arg(body)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(not(all(target_os = "macos", not(test))))]
fn show(_title: &str, _body: &str, _sound: bool, _id: Option<String>) {}

#[cfg(all(target_os = "macos", not(test)))]
mod native {
    use std::sync::{Mutex, Once, OnceLock};

    use block2::{Block, RcBlock};
    use objc2::runtime::{AnyObject, Bool, NSObject};
    use objc2::{class, declare_class, msg_send, msg_send_id, mutability, ClassType, DeclaredClass};

    #[link(name = "UserNotifications", kind = "framework")]
    extern "C" {}

    static CLICKS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    static CTX: OnceLock<egui::Context> = OnceLock::new();

    pub fn remember(ctx: &egui::Context) {
        let _ = CTX.set(ctx.clone());
    }

    pub fn take_clicks() -> Vec<String> {
        CLICKS.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
    }

    declare_class!(
        struct NoticeDelegate;

        // SAFETY: NSObject has no subclassing rules; no ivars, no Drop.
        unsafe impl ClassType for NoticeDelegate {
            type Super = NSObject;
            type Mutability = mutability::InteriorMutable;
            const NAME: &'static str = "RookeryNoticeDelegate";
        }

        impl DeclaredClass for NoticeDelegate {}

        unsafe impl NoticeDelegate {
            /// The person clicked a banner.
            #[method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:)]
            fn clicked(&self, _center: *mut AnyObject, response: *mut AnyObject, done: &Block<dyn Fn()>) {
                let id = unsafe {
                    let n: *mut AnyObject = msg_send![response, notification];
                    let req: *mut AnyObject = if n.is_null() { n } else { msg_send![n, request] };
                    let s: *mut AnyObject = if req.is_null() { req } else { msg_send![req, identifier] };
                    text(s)
                };
                if let (Some(id), Ok(mut v)) = (id, CLICKS.lock()) {
                    v.push(id);
                }
                if let Some(ctx) = CTX.get() {
                    ctx.request_repaint();
                }
                done.call(());
            }

            /// A banner while Rookery is in front (only when the person
            /// turned "only while away" off): show it anyway.
            #[method(userNotificationCenter:willPresentNotification:withCompletionHandler:)]
            fn present(&self, _center: *mut AnyObject, _n: *mut AnyObject, done: &Block<dyn Fn(usize)>) {
                // banner | list | sound
                done.call(((1 << 4) | (1 << 3) | (1 << 1),));
            }
        }
    );

    fn ns(s: &str) -> *mut AnyObject {
        let c = std::ffi::CString::new(s.replace('\0', "")).unwrap_or_default();
        unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
    }

    unsafe fn text(s: *mut AnyObject) -> Option<String> {
        if s.is_null() {
            return None;
        }
        let c: *const std::ffi::c_char = msg_send![s, UTF8String];
        (!c.is_null()).then(|| std::ffi::CStr::from_ptr(c).to_string_lossy().into_owned())
    }

    /// Running from Rookery.app (it has a bundle id), not the bare binary.
    pub fn in_bundle() -> bool {
        static IN: OnceLock<bool> = OnceLock::new();
        *IN.get_or_init(|| unsafe {
            let b: *mut AnyObject = msg_send![class!(NSBundle), mainBundle];
            if b.is_null() {
                return false;
            }
            let id: *mut AnyObject = msg_send![b, bundleIdentifier];
            !id.is_null()
        })
    }

    fn center() -> *mut AnyObject {
        unsafe { msg_send![class!(UNUserNotificationCenter), currentNotificationCenter] }
    }

    /// Our delegate, set at launch: a banner clicked while Rookery was
    /// closed starts it, and macOS hands the click over only to a delegate
    /// that is already there. (No question is asked here.)
    pub fn listen() {
        static ONCE: Once = Once::new();
        if !in_bundle() {
            return;
        }
        ONCE.call_once(|| unsafe {
            let c = center();
            if c.is_null() {
                return;
            }
            let d: objc2::rc::Retained<NoticeDelegate> = msg_send_id![NoticeDelegate::class(), new];
            let _: () = msg_send![c, setDelegate: &*d];
            // the centre holds its delegate weakly: keep ours for good
            std::mem::forget(d);
        });
    }

    /// The first time: macOS's own "allow notifications?" question (asked
    /// at the first banner, not at launch).
    fn setup() {
        listen();
        static ONCE: Once = Once::new();
        ONCE.call_once(|| unsafe {
            let c = center();
            if c.is_null() {
                return;
            }
            let answered = RcBlock::new(|_granted: Bool, _err: *mut AnyObject| {});
            // alert | sound
            let _: () = msg_send![c, requestAuthorizationWithOptions: (1usize << 2) | (1usize << 1), completionHandler: &*answered];
        });
    }

    pub fn post(title: &str, body: &str, sound: bool, id: &str) {
        setup();
        unsafe {
            let c = center();
            if c.is_null() {
                return;
            }
            let content: *mut AnyObject = msg_send![class!(UNMutableNotificationContent), new];
            if content.is_null() {
                return;
            }
            let _: () = msg_send![content, setTitle: ns(title)];
            let _: () = msg_send![content, setBody: ns(body)];
            if sound {
                let s: *mut AnyObject = msg_send![class!(UNNotificationSound), defaultSound];
                let _: () = msg_send![content, setSound: s];
            }
            let req: *mut AnyObject = msg_send![class!(UNNotificationRequest), requestWithIdentifier: ns(id), content: content, trigger: std::ptr::null_mut::<AnyObject>()];
            let _: () = msg_send![content, release];
            if req.is_null() {
                return;
            }
            let none: Option<&Block<dyn Fn(*mut AnyObject)>> = None;
            let _: () = msg_send![c, addNotificationRequest: req, withCompletionHandler: none];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banners_follow_the_settings_mute_and_focus() {
        let mut app = App::demo();
        app.focused = false;
        app.notice(Kind::Finished, Some(0), "Quill finished".into(), "\n  All done.\nmore");
        let quill = app.agents[0].id;
        assert_eq!(app.banners.last().unwrap(), &Sent { title: "Quill finished".into(), body: "All done.".into(), target: Some(Target::Agent(quill)) });

        let n = app.banners.len();
        app.notices.finished = false;
        app.notice(Kind::Finished, Some(0), "x".into(), "y");
        assert_eq!(app.banners.len(), n, "turned off in settings");

        app.notices.finished = true;
        app.agents[0].notify = false;
        app.notice(Kind::Finished, Some(0), "x".into(), "y");
        assert_eq!(app.banners.len(), n, "agent muted");

        app.agents[0].notify = true;
        app.focused = true;
        app.notice(Kind::Finished, Some(0), "x".into(), "y");
        assert_eq!(app.banners.len(), n, "Rookery is in front");
        app.notices.only_away = false;
        app.notice(Kind::Finished, Some(0), "x".into(), "y");
        assert_eq!(app.banners.len(), n + 1);
    }

    #[test]
    fn a_clicked_banner_opens_its_chat_room_or_card() {
        let mut app = App::demo();
        app.focused = false;
        let (a, room) = (app.agents[1].id, app.channels[0].id);
        app.notice(Kind::Approval, Some(1), "Needs you".into(), "Allow?");
        assert_eq!(app.banners.last().unwrap().target, Some(Target::Card(a)), "an approval opens its card");
        app.notice_to(Kind::Room, Some(0), Some(Target::Room(room)), "Quill in #x".into(), "hi");
        let t = app.banners.last().unwrap().target.unwrap();
        // the identifier macOS hands back carries the target
        assert_eq!(Target::parse(&t.id(77)), Some(t));
        assert_eq!(Target::parse("someone|room|1|2"), None);
        app.tab = crate::model::Tab_::Usage;
        open(&mut app, t);
        assert!(app.tab == crate::model::Tab_::Channels && app.channels[app.selected_channel].id == room && !app.house.room_list, "the room itself, not the list");
        app.house.about = true;
        open(&mut app, Target::Card(a));
        assert!(app.tab == crate::model::Tab_::Agents && app.agents[app.selected].id == a);
        assert!(app.house.in_agent && !app.house.about, "the agent's own page, on its chat");
        // also over the launch's Home: a click that started Rookery wins
        app.house.in_agent = false;
        open(&mut app, Target::Agent(a));
        assert!(app.house.in_agent);
    }
}
