//! Files in rooms, driven the way a person does it: drop a file on the room,
//! see its chip, take one back with ×, send; and what each agent gets.

use std::path::{Path, PathBuf};

use egui::{Event, Key, Modifiers, Pos2, Rect, Vec2};

use crate::model::App;

struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("rookery-roomfiles-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("mine")).unwrap();
        Scratch { dir }
    }
    fn file(&self, name: &str, body: &[u8]) -> PathBuf {
        let p = self.dir.join("mine").join(name);
        std::fs::write(&p, body).unwrap();
        p
    }
    fn root(&self) -> PathBuf {
        self.dir.join("shared")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A busy room, every agent with a folder of its own in the scratch dir.
fn room(s: &Scratch) -> (egui::Context, App) {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::demo();
    app.onboarded = true;
    crate::apply_view(&mut app, "david-room-typing");
    app.channel_composer.clear();
    for a in &mut app.agents {
        let d = s.dir.join("agents").join(a.handle.trim_start_matches('@'));
        std::fs::create_dir_all(&d).unwrap();
        a.workspace = d.to_string_lossy().to_string();
    }
    (ctx, app)
}

fn frames(ctx: &egui::Context, app: &mut App, events: Vec<Event>, dropped: Vec<PathBuf>) {
    let mut events = Some(events);
    let mut dropped = Some(dropped);
    for _ in 0..3 {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0)));
        input.events = events.take().unwrap_or_default();
        input.dropped_files = dropped.take().unwrap_or_default().into_iter().map(|p| egui::DroppedFile { path: Some(p), ..Default::default() }).collect();
        crate::work::SPOTS.with(|s| s.borrow_mut().clear());
        let _ = ctx.run(input, |ctx| crate::shell::shell(ctx, app));
    }
}

fn spot(prefix: &str) -> Option<Rect> {
    crate::work::SPOTS.with(|s| s.borrow().iter().find(|(n, _)| n.starts_with(prefix)).map(|(_, r)| *r))
}

fn click(ctx: &egui::Context, app: &mut App, at: Pos2) {
    let b = |down| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE };
    frames(ctx, app, vec![Event::PointerMoved(at)], vec![]);
    frames(ctx, app, vec![b(true)], vec![]);
    frames(ctx, app, vec![b(false)], vec![]);
}

fn inbox(app: &App, k: usize) -> PathBuf {
    Path::new(&app.agents[k].workspace).join("rookery-inbox").join("room-the-gambits")
}

#[test]
fn dropped_files_become_chips_one_comes_off_with_x_and_the_rest_go_to_the_agent_asked() {
    let s = Scratch::new("drop");
    crate::roomfiles::with_root(&s.root(), || {
        let (ctx, mut app) = room(&s);
        let notes = s.file("notes.txt", b"The launch date is 14 March.");
        let extra = s.file("extra.csv", b"a,b\n1,2\n");
        frames(&ctx, &mut app, vec![], vec![notes.clone(), extra.clone()]);
        let names: Vec<String> = app.room_pending.iter().map(|a| a.name.clone()).collect();
        assert_eq!(names, vec!["notes.txt", "extra.csv"]);
        frames(&ctx, &mut app, vec![], vec![]);
        let x = spot("chip-remove:extra.csv").expect("the chip has a ×");
        click(&ctx, &mut app, x.center());
        assert_eq!(app.room_pending.len(), 1, "× takes one file off");

        // write to Lark and send with Enter
        app.channel_composer = "@lark-chair-of-chess what's the date in the notes?".into();
        crate::channels::FOCUS_COMPOSER.with(|f| f.set(true));
        frames(&ctx, &mut app, vec![], vec![]);
        frames(&ctx, &mut app, vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }], vec![]);
        assert!(app.room_pending.is_empty() && app.channel_composer.is_empty(), "sent");
        let ci = app.selected_channel;
        let m = app.channels[ci].messages.iter().rev().find(|m| !m.attachments.is_empty()).expect("the message has its file");
        assert_eq!(m.attachments[0].name, "notes.txt");
        let kept = crate::roomfiles::stored_path(&m.attachments[0]).unwrap();
        assert!(kept.starts_with(s.root()) && kept.exists(), "one copy for the room, in Rookery's folder");

        // Lark (asked) got a copy in its folder and its prompt says where
        let lark = app.agents[0].id;
        let (qid, _) = app.room_jobs.iter().find(|(_, (_, a))| *a == lark).map(|(q, v)| (*q, *v)).expect("Lark is asked");
        let prompt = app.agents[0].prompts.get(&qid).cloned().unwrap_or_default();
        assert!(prompt.contains("rookery-inbox/room-the-gambits/notes.txt"), "{prompt}");
        assert_eq!(std::fs::read_to_string(inbox(&app, 0).join("notes.txt")).unwrap(), "The launch date is 14 March.");
        // nobody else did
        for k in 1..app.agents.len() {
            assert!(!inbox(&app, k).exists(), "{} wasn't asked", app.agents[k].name);
        }
        // the card is drawn under the message
        frames(&ctx, &mut app, vec![], vec![]);
        assert!(spot("file-card:notes.txt").is_some());
    });
}

#[test]
fn in_turn_members_get_the_files_when_their_turn_comes() {
    let s = Scratch::new("turns");
    crate::roomfiles::with_root(&s.root(), || {
        let (_ctx, mut app) = room(&s);
        let ci = app.selected_channel;
        app.channels[ci].everyone = true;
        let f = s.file("brief.md", b"# Brief");
        assert!(matches!(app.room_offer(&f, false), Ok(crate::roomfiles::Offered::Added(_))));
        let files = std::mem::take(&mut app.room_pending);
        app.send_to_room_files(ci, "", &files).expect("files with no text go");
        let first = app.room_jobs.values().next().unwrap().1;
        let k0 = app.agents.iter().position(|a| a.id == first).unwrap();
        assert!(inbox(&app, k0).join("brief.md").exists(), "the first to answer has it");
        let next = app.channels[ci].round[0];
        let k1 = app.agents.iter().position(|a| a.id == next).unwrap();
        assert!(!inbox(&app, k1).exists(), "the next one gets it only when its turn comes");
        // the first answers; the next is asked, and gets the file then
        let qid = *app.room_jobs.keys().next().unwrap();
        app.flow_job_text(qid, "Read it.", true);
        app.flow_job_end(qid, None);
        app.tick_rooms();
        assert!(inbox(&app, k1).join("brief.md").exists());
    });
}

#[test]
fn limits_folders_and_secret_looking_files_are_handled_before_anything_is_sent() {
    let s = Scratch::new("limits");
    crate::roomfiles::with_root(&s.root(), || {
        let (_ctx, mut app) = room(&s);
        // a folder
        let e = app.room_offer(&s.dir.join("mine"), false).unwrap_err();
        assert!(e.contains("is a folder") && e.contains("Zip"), "{e}");
        // too big (a sparse file: no real disk used)
        let big = s.dir.join("mine").join("big.bin");
        std::fs::File::create(&big).unwrap().set_len(crate::roomfiles::MAX_BYTES + 1).unwrap();
        assert!(app.room_offer(&big, false).unwrap_err().contains("at most"));
        // ten fit, the eleventh doesn't
        for k in 0..10 {
            let f = s.file(&format!("f{k}.txt"), b"x");
            app.room_offer(&f, false).unwrap();
        }
        let f = s.file("f10.txt", b"x");
        assert!(app.room_offer(&f, false).unwrap_err().contains("at most 10"));
        app.room_pending.clear();
        // a secret-looking file waits for a yes
        let env = s.file(".env", b"KEY=never-real");
        assert_eq!(app.room_offer(&env, false), Ok(crate::roomfiles::Offered::Secret(".env".into())));
        assert!(app.room_pending.is_empty() && app.room_secret_ask.is_some());
        app.room_secret_yes();
        assert_eq!(app.room_pending.len(), 1);
    });
}

#[test]
fn share_file_takes_only_files_from_inside_the_agents_own_folder() {
    let s = Scratch::new("share");
    crate::roomfiles::with_root(&s.root(), || {
        let (_ctx, mut app) = room(&s);
        let ci = app.selected_channel;
        let lark = app.agents[0].id;
        let home = PathBuf::from(&app.agents[0].workspace);
        std::fs::write(home.join("summary.md"), "Top 5").unwrap();
        std::fs::write(home.join(".env"), "KEY=x").unwrap();
        let outside = s.file("outside.txt", b"not yours");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, home.join("sneaky.txt")).unwrap();
        // not answering anywhere: it goes to Lark's chat with the person
        assert!(app.share_file(lark, "summary.md", "").unwrap().contains("your chat"));
        // answering in the room: it goes in the room, as a card from Lark
        let handle = "@lark-chair-of-chess please";
        app.send_to_room(ci, handle).unwrap();
        let qid = *app.room_jobs.keys().next().unwrap();
        let k = 0;
        if let Some(q) = app.agents[k].queue.iter_mut().find(|q| q.id == qid) {
            q.state = crate::model::QueueState::Running;
        }
        let out = app.share_file(lark, "summary.md", "My top 5").unwrap();
        assert!(out.contains("The Gambits"), "{out}");
        let m = app.channels[ci].messages.last().unwrap();
        assert_eq!((m.who.as_str(), m.text.as_str(), m.attachments[0].name.as_str()), ("Lark Chair of chess", "My top 5", "summary.md"));
        assert_eq!(app.room_files(ci).first().map(|f| f.3.name.clone()), Some("summary.md".into()), "the Files view lists it");
        // refused: outside, a link out, a secret, a folder, nothing
        assert!(app.share_file(lark, &outside.to_string_lossy(), "").unwrap_err().contains("outside your folder"));
        assert!(app.share_file(lark, "../../mine/outside.txt", "").unwrap_err().contains("outside your folder"));
        assert!(app.share_file(lark, "sneaky.txt", "").unwrap_err().contains("is a link"));
        assert!(app.share_file(lark, ".env", "").unwrap_err().contains("keys or passwords"));
        assert!(app.share_file(lark, "", "").is_err());
        // and the Files view takes it out again
        let (msg, _, _, a) = app.room_files(ci).first().cloned().unwrap();
        let kept = crate::roomfiles::stored_path(&a).unwrap();
        app.delete_room_file(ci, msg, a.stored.as_deref().unwrap()).unwrap();
        assert!(!kept.exists() && app.room_files(ci).is_empty());
    });
}

#[test]
fn an_export_lists_the_files_by_name() {
    let mut m = crate::model::Message { id: 1, speaker: crate::model::Speaker::Me, who: "You".into(), text: "see this".into(), kind: crate::model::MsgKind::Text, time: "9:00".into(), delivered: true, attachments: vec![crate::model::Attachment::new("plan.pdf", 2048)] };
    let e = crate::export::entries(&[m.clone()], "x", crate::export::Scope::All, false);
    assert!(e[0].text.contains("see this") && e[0].text.contains("plan.pdf (2 KB)"), "{}", e[0].text);
    m.text.clear();
    let e = crate::export::entries(&[m], "x", crate::export::Scope::All, false);
    assert!(e[0].text.starts_with("(attached: plan.pdf"));
}

#[test]
fn a_picture_is_made_off_the_drawing_thread_and_shows_once_ready() {
    let s = Scratch::new("thumb");
    let pic = s.dir.join("mine").join("photo.png");
    image::RgbaImage::from_pixel(1200, 800, image::Rgba([200, 120, 40, 255])).save(&pic).unwrap();
    crate::roomfiles::with_root(&s.root(), || {
        let ctx = egui::Context::default();
        let t = std::time::Instant::now();
        assert!(crate::roomfiles::texture(&ctx, &pic).is_none(), "not ready on the first frame");
        assert!(t.elapsed().as_millis() < 50, "the first call doesn't wait for the picture");
        let mut tex = None;
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(25));
            tex = crate::roomfiles::texture(&ctx, &pic);
            if tex.is_some() {
                break;
            }
        }
        let tex = tex.expect("the picture arrives");
        assert!(tex.size()[0] <= 640 && tex.size()[1] <= 640, "a small copy, not the full photo");
    });
}

#[test]
fn files_dropped_on_an_agents_chat_attach_to_the_next_message() {
    let s = Scratch::new("agentdrop");
    let ok = s.file("notes.md", b"# notes");
    let secret = s.file(".env", b"KEY=1");
    let folder = s.dir.join("mine").join("a-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let ctx = egui::Context::default();
    let mut app = crate::model::App::demo();
    app.pending.clear();
    let mut input = egui::RawInput::default();
    for p in [&ok, &secret, &folder] {
        input.dropped_files.push(egui::DroppedFile { path: Some(p.clone()), ..Default::default() });
    }
    ctx.begin_pass(input);
    crate::roomfiles::agent_drops(&ctx, &mut app, egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)), "Lark");
    let _ = ctx.end_pass();
    assert_eq!(app.pending.len(), 1, "only the ordinary file is attached");
    assert_eq!(app.pending[0].name, "notes.md");
    assert_eq!(app.pending[0].path.as_deref(), Some(ok.to_string_lossy().as_ref()));
}
