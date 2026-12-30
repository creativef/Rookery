//! The room's message box driven with real key presses, the way a person
//! types: "@Lar", the list, Enter, Esc, Backspace, and who gets the message.

use egui::{Event, Key, Modifiers, Pos2, Rect, Vec2};

fn frames(ctx: &egui::Context, app: &mut crate::model::App, events: Vec<Event>) -> egui::FullOutput {
    let mut out = None;
    let mut events = Some(events);
    for _ in 0..3 {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0)));
        // the events arrive in one frame, then two quiet frames follow
        input.events = events.take().unwrap_or_default();
        crate::work::SPOTS.with(|s| s.borrow_mut().clear());
        out = Some(ctx.run(input, |ctx| crate::shell::shell(ctx, app)));
    }
    out.unwrap()
}

fn key(k: Key) -> Event {
    Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
}

fn rows() -> Vec<String> {
    crate::work::SPOTS.with(|s| s.borrow().iter().filter_map(|(n, _)| n.strip_prefix("mention-row:").map(|x| x.to_string())).collect())
}

fn room(view: &str) -> (egui::Context, crate::model::App) {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = crate::model::App::demo();
    app.onboarded = true;
    crate::apply_view(&mut app, view);
    (ctx, app)
}

#[test]
fn typing_at_lar_offers_lark_enter_picks_the_handle_and_the_message_goes_to_lark_alone() {
    let (ctx, mut app) = room("david-room-typing");
    frames(&ctx, &mut app, vec![]);
    let shown = rows();
    assert!(shown.first().is_some_and(|r| r.ends_with("Lark Chair of chess")), "the list opens with Lark: {shown:?}");

    // Enter picks; it does not send
    let before = app.channels[app.selected_channel].messages.len();
    frames(&ctx, &mut app, vec![key(Key::Enter)]);
    assert_eq!(app.channel_composer, "@lark-chair-of-chess ");
    assert_eq!(app.channels[app.selected_channel].messages.len(), before, "Enter with the list open must not send");
    assert!(rows().is_empty(), "the list closes after a pick");

    // now Enter sends, and only Lark is asked
    frames(&ctx, &mut app, vec![Event::Text("top 5 please".into())]);
    assert_eq!(app.channel_composer, "@lark-chair-of-chess top 5 please");
    frames(&ctx, &mut app, vec![key(Key::Enter)]);
    assert!(app.channel_composer.is_empty(), "sent");
    let lark = app.agents[0].id;
    let asked: Vec<u64> = app.room_jobs.values().map(|(_, a)| *a).collect();
    assert_eq!(asked, vec![lark], "only the mentioned agent answers");
}

#[test]
fn down_and_tab_pick_the_next_member_and_esc_closes_the_list() {
    let (ctx, mut app) = room("david-room-typing");
    app.channel_composer = "@".into();
    crate::channels::FOCUS_COMPOSER.with(|f| f.set(true));
    frames(&ctx, &mut app, vec![]);
    let shown = rows();
    assert!(shown.len() >= 6 && shown.last().is_some_and(|r| r.ends_with("everyone")), "{shown:?}");
    frames(&ctx, &mut app, vec![key(Key::ArrowDown), key(Key::Tab)]);
    assert_eq!(app.channel_composer, "@tansy ");

    let (ctx, mut app) = room("david-room-typing");
    frames(&ctx, &mut app, vec![]);
    assert!(!rows().is_empty());
    frames(&ctx, &mut app, vec![key(Key::Escape)]);
    assert!(rows().is_empty(), "Esc closes the list");
    assert_eq!(app.channel_composer, "@Lar", "Esc keeps the text");
}

#[test]
fn backspace_right_after_a_mention_takes_the_whole_token() {
    let (ctx, mut app) = room("david-room-typing");
    app.channel_composer = "ask @wilma ".into();
    crate::channels::FOCUS_COMPOSER.with(|f| f.set(true));
    frames(&ctx, &mut app, vec![]);
    frames(&ctx, &mut app, vec![key(Key::Backspace)]);
    assert_eq!(app.channel_composer, "ask ");
    // an ordinary word loses one letter
    frames(&ctx, &mut app, vec![Event::Text("wil".into())]);
    assert_eq!(app.channel_composer, "ask wil");
    frames(&ctx, &mut app, vec![key(Key::Backspace)]);
    assert_eq!(app.channel_composer, "ask wi");
}

#[test]
fn a_full_name_with_spaces_and_a_handle_both_reach_the_member() {
    let (_ctx, app) = room("david-room");
    let ci = app.selected_channel;
    let (lark, wilma) = (app.agents[0].id, app.agents[2].id);
    assert_eq!(app.leading_mentions(ci, "@Lark Chair of chess what next?"), Ok(Some(vec![lark])));
    assert_eq!(app.leading_mentions(ci, "@lark-chair-of-chess, @Wilma Bookkeeper: go"), Ok(Some(vec![lark, wilma])));
    assert_eq!(app.room_answerers(ci, "please, @Lark Chair of chess"), vec![lark]);
    assert!(app.leading_mentions(ci, "@Larry hi").is_err(), "an unknown name is refused, not sent to someone else");
}

fn row_rect(name: &str) -> Option<Rect> {
    crate::work::SPOTS.with(|s| s.borrow().iter().find(|(n, _)| n.starts_with("mention-row:") && n.ends_with(name)).map(|(_, r)| *r))
}

/// A real mouse: move, press (a frame), release (a frame), as egui gets it.
fn click(ctx: &egui::Context, app: &mut crate::model::App, at: Pos2) {
    let press = |down: bool| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE };
    frames(ctx, app, vec![Event::PointerMoved(at)]);
    frames(ctx, app, vec![press(true)]);
    frames(ctx, app, vec![press(false)]);
}

#[test]
fn clicking_a_name_in_the_list_puts_it_in_the_box_and_keeps_typing_there() {
    let (ctx, mut app) = room("david-room-typing");
    app.channel_composer = "@".into();
    crate::channels::FOCUS_COMPOSER.with(|f| f.set(true));
    frames(&ctx, &mut app, vec![]);
    let r = row_rect("Wilma Bookkeeper").expect("Wilma is in the list");
    click(&ctx, &mut app, r.center());
    assert_eq!(app.channel_composer, "@wilma ");
    let edit = egui::Id::new(("room_composer", app.channels[app.selected_channel].id)).with("edit");
    assert!(ctx.memory(|m| m.has_focus(edit)), "the box has the focus again");
    let caret = egui::TextEdit::load_state(&ctx, edit).and_then(|s| s.cursor.char_range()).map(|c| c.primary.index);
    assert_eq!(caret, Some("@wilma ".len()), "the caret is after the name");
    frames(&ctx, &mut app, vec![Event::Text("go".into())]);
    assert_eq!(app.channel_composer, "@wilma go");
}

#[test]
fn a_long_list_scrolls_and_the_last_members_can_be_reached() {
    // ten members, like a busy room: the list scrolls, and Up from the top
    // goes to @everyone at the bottom, which comes into view
    let (ctx, mut app) = room("david-room-typing");
    let ci = app.selected_channel;
    let base = app.agents[0].clone();
    for (k, n) in ["Jasmine Newsletter Assistant", "Mabel Trophies Design Creator", "Pascal Membership Checker", "Wren Ten"].iter().enumerate() {
        let mut a = base.clone();
        a.id = 9000 + k as u64;
        a.name = n.to_string();
        a.handle = format!("@{}", n.split(' ').next().unwrap().to_lowercase());
        app.agents.push(a.clone());
        app.channels[ci].members.push(a.id);
    }
    app.channel_composer = "@".into();
    crate::channels::FOCUS_COMPOSER.with(|f| f.set(true));
    frames(&ctx, &mut app, vec![]);
    frames(&ctx, &mut app, vec![key(Key::ArrowUp)]);
    frames(&ctx, &mut app, vec![]);
    let r = row_rect("everyone").expect("@everyone is drawn");
    let view = crate::work::SPOTS.with(|s| s.borrow().iter().find(|(n, _)| n == "mention-list").map(|(_, r)| *r)).unwrap();
    assert!(view.contains_rect(r), "@everyone is scrolled into view: {r:?} {view:?}");
    // and a click reaches it there
    click(&ctx, &mut app, r.center());
    assert_eq!(app.channel_composer, "@everyone ");
}

#[test]
fn the_list_grows_to_fit_when_it_opens_again_with_more_names() {
    // the case: "@Lar" (one name), pick, then "@" again: all of them show
    let (ctx, mut app) = room("david-room-typing");
    frames(&ctx, &mut app, vec![]);
    frames(&ctx, &mut app, vec![key(Key::Enter)]);
    frames(&ctx, &mut app, vec![Event::Text("go @".into())]);
    frames(&ctx, &mut app, vec![]);
    let boxed = crate::work::SPOTS.with(|s| s.borrow().iter().find(|(n, _)| n == "composer").map(|(_, r)| *r)).unwrap();
    let r = row_rect("Barnaby Z (Endgame) Specialist").expect("drawn");
    assert!(r.bottom() < boxed.top(), "six names show without scrolling: {r:?} {boxed:?}");
    let view = crate::work::SPOTS.with(|s| s.borrow().iter().find(|(n, _)| n == "mention-list").map(|(_, r)| *r)).unwrap();
    assert!(view.contains_rect(r), "Barnaby is inside the visible list: {r:?} {view:?}");
    let top = row_rect("Lark Chair of chess").unwrap();
    assert!(top.top() > 0.0 && top.bottom() < r.top());
}
