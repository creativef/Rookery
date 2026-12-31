// Rookery — the Mac menu bar: Rookery, Edit, View, Go, Window and Help,
// listing the commands the app already has, with their shortcuts, so they
// can be found the Mac way. A menu item puts a command in a queue; the next
// frame runs it (`take` / `run`). Cmd+, opens Settings and Cmd+F searches.

use crate::model::{App, Tab_};
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Settings,
    Help,
    Find,
    Palette,
    NewAgent,
    NewRoom,
    Page(Tab_),
    ZoomIn,
    ZoomOut,
    ZoomReset,
    TextBigger,
    TextSmaller,
    Calm,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Shortcuts,
}

static QUEUE: Mutex<Vec<Cmd>> = Mutex::new(Vec::new());
/// Edit commands become the events egui's text boxes already understand,
/// added to the next frame's input.
static EVENTS: Mutex<Vec<egui::Event>> = Mutex::new(Vec::new());

pub fn push(c: Cmd) {
    if let Ok(mut q) = QUEUE.lock() {
        q.push(c);
    }
}

/// The edit events waiting for the next frame (main.rs adds them to input).
pub fn take_events() -> Vec<egui::Event> {
    EVENTS.lock().map(|mut e| std::mem::take(&mut *e)).unwrap_or_default()
}

/// Run what the menus asked for since the last frame.
pub fn run_pending(ctx: &egui::Context, app: &mut App) {
    let cmds = QUEUE.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
    for c in cmds {
        run(ctx, app, c);
    }
}

const FIND_KEY: &str = "rookery_find";

/// The search box of the screen in front takes the focus when this is set
/// (Settings has one; elsewhere Find opens the palette, which searches
/// every chat and room).
pub fn wants_find(ctx: &egui::Context) -> bool {
    let id = egui::Id::new(FIND_KEY);
    let on = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    if on {
        ctx.data_mut(|d| d.remove::<bool>(id));
    }
    on
}

pub fn run(ctx: &egui::Context, app: &mut App, c: Cmd) {
    let edit = |e: egui::Event| {
        if let Ok(mut q) = EVENTS.lock() {
            q.push(e);
        }
        ctx.request_repaint();
    };
    let key = |k: egui::Key, shift: bool| egui::Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers { command: true, mac_cmd: true, shift, ..Default::default() },
    };
    match c {
        Cmd::Settings => app.tab = Tab_::Settings,
        Cmd::Find => {
            // search everything (the palette), except Settings' own search
            if matches!(app.tab, Tab_::Settings) {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(FIND_KEY), true));
            } else {
                open_palette(app);
            }
        }
        Cmd::Palette => {
            if app.palette_open {
                app.palette_open = false;
            } else {
                open_palette(app);
            }
        }
        Cmd::NewAgent => {
            app.tab = Tab_::Agents;
            crate::creator::open_draft(app);
        }
        Cmd::NewRoom => {
            app.tab = Tab_::Channels;
            app.house.room_list = true;
            if app.room_form.is_none() {
                app.open_new_room();
            }
        }
        // the same start as the house's own menu: Home at the house, Rooms at the list
        Cmd::Page(t) => {
            app.tab = t;
            match t {
                Tab_::Agents => app.house.in_agent = false,
                Tab_::Channels => app.house.room_list = true,
                Tab_::Projects => crate::projects_ui::street_view(app),
                _ => {}
            }
        }
        Cmd::ZoomIn => crate::sizes::zoom_by(app, 0.1),
        Cmd::ZoomOut => crate::sizes::zoom_by(app, -0.1),
        Cmd::ZoomReset => {
            app.zoom = 1.0;
            app.text_size = 100;
        }
        Cmd::TextBigger => crate::sizes::text_by(app, 5),
        Cmd::TextSmaller => crate::sizes::text_by(app, -5),
        Cmd::Calm => {
            app.calm = !app.calm;
            app.say(if app.calm { "Calm motion on" } else { "Calm motion off" });
        }
        Cmd::Undo => edit(key(egui::Key::Z, false)),
        Cmd::Redo => edit(key(egui::Key::Z, true)),
        Cmd::SelectAll => edit(key(egui::Key::A, false)),
        Cmd::Cut => edit(egui::Event::Cut),
        Cmd::Copy => edit(egui::Event::Copy),
        Cmd::Paste => {
            if let Some(t) = pasteboard_text() {
                edit(egui::Event::Paste(t));
            } else if let Some(png) = pasteboard_png() {
                paste_picture(app, &png);
            }
        }
        Cmd::Help => {
            app.tab = Tab_::Settings;
            app.settings_section = crate::settings::HELP;
        }
        Cmd::Shortcuts => {
            app.tab = Tab_::Settings;
            app.say("Keyboard shortcuts are under Settings > Keyboard");
        }
    }
    ctx.request_repaint();
}

fn open_palette(app: &mut App) {
    app.palette_open = true;
    app.palette_query.clear();
    app.palette_sel = 0;
    app.palette_focus = true;
}

/// Every menu, in order: (menu title, items). An item is (title, command,
/// key, modifiers) or a separator (empty title). Kept as data so a test can
/// check the menus and their shortcuts without a Mac menu bar.
pub type Item = (&'static str, Option<Cmd>, &'static str, Mods);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Mods {
    pub shift: bool,
    pub option: bool,
}

const N: Mods = Mods { shift: false, option: false };
const SHIFT: Mods = Mods { shift: true, option: false };
const SEP: Item = ("", None, "", N);

pub fn menus() -> Vec<(&'static str, Vec<Item>)> {
    vec![
        (
            "Edit",
            vec![
                ("Undo", Some(Cmd::Undo), "z", N),
                ("Redo", Some(Cmd::Redo), "z", SHIFT),
                SEP,
                ("Cut", Some(Cmd::Cut), "x", N),
                ("Copy", Some(Cmd::Copy), "c", N),
                ("Paste", Some(Cmd::Paste), "v", N),
                ("Select All", Some(Cmd::SelectAll), "a", N),
                SEP,
                ("Find\u{2026}", Some(Cmd::Find), "f", N),
            ],
        ),
        (
            "View",
            vec![
                ("Command Palette\u{2026}", Some(Cmd::Palette), "k", N),
                SEP,
                ("Bigger Interface", Some(Cmd::ZoomIn), "=", N),
                ("Smaller Interface", Some(Cmd::ZoomOut), "-", N),
                ("Actual Size", Some(Cmd::ZoomReset), "0", N),
                SEP,
                ("Bigger Text", Some(Cmd::TextBigger), "", N),
                ("Smaller Text", Some(Cmd::TextSmaller), "", N),
                SEP,
                ("Calm Motion", Some(Cmd::Calm), "", N),
            ],
        ),
        (
            "Go",
            vec![
                ("New Agent\u{2026}", Some(Cmd::NewAgent), "n", N),
                ("New Room\u{2026}", Some(Cmd::NewRoom), "n", SHIFT),
                SEP,
                // the house's own order, the same numbers as its keys
                ("Home", Some(Cmd::Page(Tab_::Agents)), "1", N),
                ("Rooms", Some(Cmd::Page(Tab_::Channels)), "2", N),
                ("Projects", Some(Cmd::Page(Tab_::Projects)), "3", N),
                ("Work", Some(Cmd::Page(Tab_::Tasks)), "4", N),
                ("Library", Some(Cmd::Page(Tab_::Library)), "5", N),
                SEP,
                ("Schedule", Some(Cmd::Page(Tab_::Schedule)), "6", N),
                ("Workflows", Some(Cmd::Page(Tab_::Workflows)), "7", N),
                ("Costs", Some(Cmd::Page(Tab_::Usage)), "8", N),
                ("Browser", Some(Cmd::Page(Tab_::Browser)), "", N),
            ],
        ),
        ("Help", vec![("Rookery Help", Some(Cmd::Help), "?", N), ("Keyboard Shortcuts", Some(Cmd::Shortcuts), "", N)]),
    ]
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, Sel};
    use objc2::{class, declare_class, msg_send, msg_send_id, mutability, sel, ClassType, DeclaredClass};

    declare_class!(
        struct MenuTarget;

        // SAFETY: NSObject has no subclassing rules; no ivars, no Drop.
        unsafe impl ClassType for MenuTarget {
            type Super = NSObject;
            type Mutability = mutability::InteriorMutable;
            const NAME: &'static str = "RookeryMenuTarget";
        }

        impl DeclaredClass for MenuTarget {}

        unsafe impl MenuTarget {
            #[method(rookeryMenu:)]
            fn picked(&self, sender: *mut AnyObject) {
                let tag: isize = unsafe { msg_send![sender, tag] };
                if let Some(c) = COMMANDS.lock().ok().and_then(|v| v.get(tag as usize).copied()) {
                    push(c);
                }
            }
        }
    );

    static COMMANDS: Mutex<Vec<Cmd>> = Mutex::new(Vec::new());

    fn ns(s: &str) -> *mut AnyObject {
        let c = std::ffi::CString::new(s).unwrap_or_default();
        unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
    }

    const CMD: usize = 1 << 20;
    const SHIFT_MASK: usize = 1 << 17;
    const OPTION_MASK: usize = 1 << 19;
    const CONTROL_MASK: usize = 1 << 18;

    fn item(title: &str, action: Option<Sel>, key: &str, mask: usize) -> *mut AnyObject {
        unsafe {
            let i: *mut AnyObject = msg_send![class!(NSMenuItem), alloc];
            let i: *mut AnyObject = msg_send![i, initWithTitle: ns(title), action: action, keyEquivalent: ns(key)];
            if !key.is_empty() {
                let _: () = msg_send![i, setKeyEquivalentModifierMask: mask];
            }
            i
        }
    }

    fn separator() -> *mut AnyObject {
        unsafe { msg_send![class!(NSMenuItem), separatorItem] }
    }

    fn menu(title: &str) -> *mut AnyObject {
        unsafe {
            let m: *mut AnyObject = msg_send![class!(NSMenu), alloc];
            msg_send![m, initWithTitle: ns(title)]
        }
    }

    fn add(m: *mut AnyObject, i: *mut AnyObject) {
        unsafe {
            let _: () = msg_send![m, addItem: i];
        }
    }

    /// Put the menu bar up (once, on the main thread, after the app started).
    pub fn install() {
        let target: Retained<MenuTarget> = unsafe { msg_send_id![MenuTarget::alloc(), init] };
        // menu items hold their target weakly: it lives as long as the app
        let target: &'static MenuTarget = Box::leak(Box::new(target));
        let target_ptr = target as *const MenuTarget as *mut AnyObject;
        let mut commands = Vec::new();
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let bar = menu("");

            // Rookery
            let app_menu = menu("Rookery");
            add(app_menu, item("About Rookery", Some(sel!(orderFrontStandardAboutPanel:)), "", 0));
            add(app_menu, separator());
            let settings = item("Settings\u{2026}", Some(sel!(rookeryMenu:)), ",", CMD);
            let _: () = msg_send![settings, setTarget: target_ptr];
            let _: () = msg_send![settings, setTag: commands.len() as isize];
            commands.push(Cmd::Settings);
            add(app_menu, settings);
            add(app_menu, separator());
            add(app_menu, item("Hide Rookery", Some(sel!(hide:)), "h", CMD));
            add(app_menu, item("Hide Others", Some(sel!(hideOtherApplications:)), "h", CMD | OPTION_MASK));
            add(app_menu, item("Show All", Some(sel!(unhideAllApplications:)), "", 0));
            add(app_menu, separator());
            add(app_menu, item("Quit Rookery", Some(sel!(terminate:)), "q", CMD));
            let top = item("Rookery", None, "", 0);
            let _: () = msg_send![top, setSubmenu: app_menu];
            add(bar, top);

            let mut window_menu = std::ptr::null_mut();
            let mut help_menu = std::ptr::null_mut();
            for (title, items) in menus() {
                let m = menu(title);
                for (t, c, key, mods) in items {
                    if t.is_empty() {
                        add(m, separator());
                        continue;
                    }
                    let mut mask = CMD;
                    if mods.shift {
                        mask |= SHIFT_MASK;
                    }
                    if mods.option {
                        mask |= OPTION_MASK;
                    }
                    let i = item(t, Some(sel!(rookeryMenu:)), key, mask);
                    let _: () = msg_send![i, setTarget: target_ptr];
                    let _: () = msg_send![i, setTag: commands.len() as isize];
                    commands.push(c.unwrap_or(Cmd::Palette));
                    add(m, i);
                }
                if title == "Help" {
                    help_menu = m;
                }
                let top = item(title, None, "", 0);
                let _: () = msg_send![top, setSubmenu: m];
                add(bar, top);
                if title == "Go" {
                    // Window sits between Go and Help, as on every Mac app
                    let w = menu("Window");
                    // ⌘W puts the window away; Rookery keeps running in
                    // the Dock and menu bar, and its agents carry on
                    add(w, item("Close Window", Some(sel!(hide:)), "w", CMD));
                    add(w, item("Minimize", Some(sel!(performMiniaturize:)), "m", CMD));
                    add(w, item("Zoom", Some(sel!(performZoom:)), "", 0));
                    add(w, item("Enter Full Screen", Some(sel!(toggleFullScreen:)), "f", CMD | CONTROL_MASK));
                    add(w, separator());
                    add(w, item("Bring All to Front", Some(sel!(arrangeInFront:)), "", 0));
                    let wt = item("Window", None, "", 0);
                    let _: () = msg_send![wt, setSubmenu: w];
                    add(bar, wt);
                    window_menu = w;
                }
            }
            if let Ok(mut c) = COMMANDS.lock() {
                *c = commands;
            }
            let _: () = msg_send![app, setMainMenu: bar];
            if !window_menu.is_null() {
                let _: () = msg_send![app, setWindowsMenu: window_menu];
            }
            if !help_menu.is_null() {
                let _: () = msg_send![app, setHelpMenu: help_menu];
            }
        }
    }

    /// The number on Rookery's Dock icon ("" clears it).
    /// Bring another running app (by its process id) to the front.
    pub fn bring_forward(pid: i32) {
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSRunningApplication), runningApplicationWithProcessIdentifier: pid];
            if !app.is_null() {
                // NSApplicationActivateAllWindows
                let _: bool = msg_send![app, activateWithOptions: 1usize];
            }
        }
    }

    pub fn set_badge(text: &str) {
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let tile: *mut AnyObject = msg_send![app, dockTile];
            if tile.is_null() {
                return;
            }
            let label: *mut AnyObject = if text.is_empty() { std::ptr::null_mut() } else { ns(text) };
            let _: () = msg_send![tile, setBadgeLabel: label];
        }
    }

    /// Put a PNG file on the Mac's clipboard, as a picture.
    pub fn pasteboard_png(path: &std::path::Path) -> bool {
        let Some(p) = path.to_str() else { return false };
        unsafe {
            let data: *mut AnyObject = msg_send![class!(NSData), dataWithContentsOfFile: ns(p)];
            if data.is_null() {
                return false;
            }
            let pb: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
            if pb.is_null() {
                return false;
            }
            let _: isize = msg_send![pb, clearContents];
            let ok: bool = msg_send![pb, setData: data, forType: ns("public.png")];
            ok
        }
    }

    /// A picture on the clipboard as PNG (TIFF ones are converted).
    pub fn pasteboard_png_bytes() -> Option<Vec<u8>> {
        unsafe {
            let pb: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
            if pb.is_null() {
                return None;
            }
            let mut data: *mut AnyObject = msg_send![pb, dataForType: ns("public.png")];
            if data.is_null() {
                let tiff: *mut AnyObject = msg_send![pb, dataForType: ns("public.tiff")];
                if tiff.is_null() {
                    return None;
                }
                let rep: *mut AnyObject = msg_send![class!(NSBitmapImageRep), imageRepWithData: tiff];
                if rep.is_null() {
                    return None;
                }
                let props: *mut AnyObject = msg_send![class!(NSDictionary), dictionary];
                data = msg_send![rep, representationUsingType: 4usize, properties: props];
                if data.is_null() {
                    return None;
                }
            }
            let len: usize = msg_send![data, length];
            let bytes: *const u8 = msg_send![data, bytes];
            if bytes.is_null() || len == 0 {
                return None;
            }
            Some(std::slice::from_raw_parts(bytes, len).to_vec())
        }
    }

    pub fn start_dictation() -> bool {
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let none: *mut AnyObject = std::ptr::null_mut();
            let ok: bool = msg_send![app, sendAction: sel!(startDictation:), to: none, from: none];
            ok
        }
    }

    /// The text on the Mac's clipboard, for Paste from the Edit menu.
    pub fn pasteboard_text() -> Option<String> {
        unsafe {
            let pb: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
            if pb.is_null() {
                return None;
            }
            let s: *mut AnyObject = msg_send![pb, stringForType: ns("public.utf8-plain-text")];
            if s.is_null() {
                return None;
            }
            let c: *const std::ffi::c_char = msg_send![s, UTF8String];
            if c.is_null() {
                return None;
            }
            Some(std::ffi::CStr::from_ptr(c).to_string_lossy().into_owned())
        }
    }
}

/// Put up the menu bar, once. Never in tests or pictures.
pub fn install_once() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        #[cfg(target_os = "macos")]
        native::install();
    });
}

/// Everything that waits for the person, each once: a sign-in in a project is
/// a card in its agent's chat and on the project's page.
pub(crate) fn waiting_for_you(app: &App) -> usize {
    let twice: usize = app.projects.list.iter().map(|p| p.waiting.len()).sum();
    (app.needs_count() + app.projects.needs()).saturating_sub(twice)
}

/// What the Dock icon's badge says: cards waiting on you plus unread
/// replies, nothing when there are none.
pub fn badge_text(app: &App) -> String {
    let n = waiting_for_you(app) + app.agents.iter().filter(|a| !a.archived).map(|a| a.unread as usize).sum::<usize>();
    match n {
        0 => String::new(),
        1..=99 => n.to_string(),
        _ => "99+".into(),
    }
}

/// Put the badge on the Dock icon when it changes (never in tests or pictures).
pub fn update_badge(app: &App) {
    static LAST: Mutex<Option<String>> = Mutex::new(None);
    let t = badge_text(app);
    let Ok(mut last) = LAST.lock() else { return };
    if last.as_deref() == Some(t.as_str()) {
        return;
    }
    #[cfg(target_os = "macos")]
    native::set_badge(&t);
    *last = Some(t);
}

/// Bring the Rookery that's already open to the front.
pub fn bring_forward(pid: i32) {
    #[cfg(target_os = "macos")]
    native::bring_forward(pid);
    let _ = pid;
}

/// A saved picture onto the clipboard (the Roost card).
pub fn copy_png(path: &std::path::Path) -> bool {
    #[cfg(target_os = "macos")]
    return native::pasteboard_png(path);
    #[allow(unreachable_code)]
    {
        let _ = path;
        false
    }
}

/// A picture on the clipboard (a screenshot), as PNG bytes.
fn pasteboard_png() -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    return native::pasteboard_png_bytes();
    #[allow(unreachable_code)]
    None
}

/// Where a pasted picture is kept until it is sent.
pub fn pasted_path(dir: &std::path::Path, stamp: &str) -> std::path::PathBuf {
    dir.join("pasted").join(format!("Pasted picture {stamp}.png"))
}

/// Save a pasted picture and attach it to the chat or room in front.
pub fn paste_picture(app: &mut App, png: &[u8]) {
    // tests and pictures never write to the real folder
    let dir = if crate::demo_only() || cfg!(test) { std::env::temp_dir().join(format!("rookery-demo-{}", std::process::id())) } else { crate::persist::data_dir() };
    let path = pasted_path(&dir, &stamp());
    if std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| std::fs::write(&path, png)).is_err() {
        app.say("Couldn't keep the pasted picture");
        return;
    }
    if app.tab == Tab_::Channels {
        crate::roomfiles::offer_all(app, vec![path]);
    } else {
        let mut a = crate::model::Attachment::new(path.file_name().unwrap().to_string_lossy().to_string(), png.len() as u64);
        a.path = Some(path.display().to_string());
        match app.attach(a) {
            Ok(()) => app.say("Pasted picture attached"),
            Err(e) => app.say(format!("{e:?}")),
        }
    }
}

fn stamp() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("{}", t % 100_000_000)
}

/// Ask the Mac to start dictation into the box that has the cursor.
/// False when nothing took it (dictation off, or no text box focused).
pub fn start_dictation() -> bool {
    #[cfg(target_os = "macos")]
    return native::start_dictation();
    #[allow(unreachable_code)]
    false
}

fn pasteboard_text() -> Option<String> {
    #[cfg(target_os = "macos")]
    return native::pasteboard_text();
    #[allow(unreachable_code)]
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_pasted_screenshot_is_attached_to_the_chat_in_front() {
        let mut app = crate::model::App::demo();
        app.tab = Tab_::Agents;
        let png = [0x89u8, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0];
        let before = app.pending.len();
        super::paste_picture(&mut app, &png);
        assert_eq!(app.pending.len(), before + 1, "attached");
        let p = app.pending.last().unwrap().path.clone().unwrap();
        assert!(p.starts_with(&std::env::temp_dir().display().to_string()) && std::path::Path::new(&p).exists(), "kept in a temp folder in tests: {p}");
        assert!(p.ends_with(".png"));
    }

    use super::*;

    #[test]
    fn the_menus_list_the_apps_commands_with_mac_shortcuts() {
        let all: Vec<Item> = menus().into_iter().flat_map(|(_, i)| i).collect();
        let key_of = |c: Cmd| all.iter().find(|i| i.1 == Some(c)).map(|i| (i.2, i.3));
        assert_eq!(key_of(Cmd::Find), Some(("f", N)));
        assert_eq!(key_of(Cmd::Copy), Some(("c", N)));
        assert_eq!(key_of(Cmd::Redo), Some(("z", SHIFT)));
        assert_eq!(key_of(Cmd::Palette), Some(("k", N)));
        // no two items share a shortcut
        let mut keys: Vec<(&str, Mods)> = all.iter().filter(|i| !i.2.is_empty()).map(|i| (i.2, i.3)).collect();
        let n = keys.len();
        keys.sort_by(|a, b| (a.0, a.1.shift).cmp(&(b.0, b.1.shift)));
        keys.dedup();
        assert_eq!(keys.len(), n, "a shortcut is used twice");
        let titles: Vec<&str> = menus().iter().map(|m| m.0).collect();
        assert_eq!(titles, ["Edit", "View", "Go", "Help"]);
        // the menu bar takes Cmd+number first on a Mac, so its numbers must
        // be the house's: Home, Rooms, Projects, Work, Library, Schedule, Workflows, Costs
        let go = |k: &str| all.iter().find(|i| i.2 == k && i.3 == N && matches!(i.1, Some(Cmd::Page(_)))).and_then(|i| i.1);
        assert!(go("1") == Some(Cmd::Page(Tab_::Agents)));
        assert!(go("3") == Some(Cmd::Page(Tab_::Projects)));
        assert!(go("5") == Some(Cmd::Page(Tab_::Library)));
        assert!(go("6") == Some(Cmd::Page(Tab_::Schedule)));
        assert!(go("8") == Some(Cmd::Page(Tab_::Usage)));
    }

    /// ⌘W is free for Close Window (which hides Rookery, so its agents run on).
    #[test]
    fn command_w_is_left_for_close_window() {
        let all: Vec<Item> = menus().into_iter().flat_map(|(_, i)| i).collect();
        assert!(all.iter().all(|i| !(i.2 == "w" && !i.3.shift && !i.3.option)), "⌘W is taken");
    }

    #[test]
    fn the_dock_badge_counts_what_waits_on_you() {
        let mut app = App::demo();
        for a in app.agents.iter_mut() {
            a.unread = 0;
        }
        crate::projects_demo::view(&mut app, "project-dash");
        assert_eq!(app.projects.needs(), 2, "a project's open questions count too");
        let needs = app.needs_count() + app.projects.needs();
        assert_eq!(badge_text(&app), if needs == 0 { String::new() } else { needs.to_string() });
        app.agents[0].unread = 2;
        assert_eq!(badge_text(&app), (needs + 2).to_string());
    }

    #[test]
    fn settings_and_find_do_what_they_say() {
        let ctx = egui::Context::default();
        let mut app = App::demo();
        app.tab = Tab_::Usage;
        run(&ctx, &mut app, Cmd::Settings);
        assert!(app.tab == Tab_::Settings);
        run(&ctx, &mut app, Cmd::Find);
        assert!(wants_find(&ctx), "Settings' search takes the focus");
        assert!(!wants_find(&ctx), "once");
        app.tab = Tab_::Usage;
        run(&ctx, &mut app, Cmd::Find);
        assert!(app.palette_open, "no search box here: the palette opens");
        run(&ctx, &mut app, Cmd::Page(Tab_::Library));
        assert!(app.tab == Tab_::Library);
        run(&ctx, &mut app, Cmd::Copy);
        assert_eq!(take_events(), vec![egui::Event::Copy]);
    }
}
