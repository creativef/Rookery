//! Copying and editing what's on screen, driven the way a person does it:
//! drag across a message and press Cmd+C, the Copy mark on a message, and
//! Copy and Edit on a board note.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2};

const SIZE: Vec2 = Vec2::new(1440.0, 900.0);

fn room(view: &str) -> (egui::Context, crate::model::App) {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    crate::theme::allow_relayout(&ctx);
    let mut app = crate::model::App::demo();
    app.onboarded = true;
    crate::apply_view(&mut app, view);
    (ctx, app)
}

/// One frame with these events; returns what the frame put on the clipboard.
fn frame(ctx: &egui::Context, app: &mut crate::model::App, events: Vec<Event>) -> egui::FullOutput {
    let mut input = egui::RawInput::default();
    input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
    input.events = events;
    crate::work::SPOTS.with(|s| s.borrow_mut().clear());
    ctx.run(input, |ctx| crate::shell::shell(ctx, app))
}

fn settle(ctx: &egui::Context, app: &mut crate::model::App) {
    for _ in 0..4 {
        frame(ctx, app, vec![]);
    }
}

fn spot(name: &str) -> Option<Rect> {
    crate::work::SPOTS.with(|s| s.borrow().iter().rev().find(|(n, _)| n == name).map(|(_, r)| *r))
}

fn spot_starting(prefix: &str) -> Option<(String, Rect)> {
    crate::work::SPOTS.with(|s| s.borrow().iter().find(|(n, _)| n.starts_with(prefix)).cloned())
}

fn press(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

fn copied(o: &egui::FullOutput) -> String {
    o.platform_output.copied_text.clone()
}

/// Click at a point: move there, press, release; returns the clipboard of
/// the frames that followed.
fn click(ctx: &egui::Context, app: &mut crate::model::App, p: Pos2) -> String {
    let mut got = String::new();
    for ev in [vec![Event::PointerMoved(p)], vec![press(p, true)], vec![press(p, false)], vec![]] {
        let o = frame(ctx, app, ev);
        if !copied(&o).is_empty() {
            got = copied(&o);
        }
    }
    got
}

#[test]
fn dragging_across_a_message_and_pressing_cmd_c_copies_those_words() {
    let (ctx, mut app) = room("david-room");
    app.board_open = false;
    settle(&ctx, &mut app);
    let (name, r) = spot_starting("msg-words:").expect("a message's words are on screen");
    let id: u64 = name.trim_start_matches("msg-words:").parse().unwrap();
    let text = crate::widgets::md_plain(&app.channels[app.selected_channel].messages.iter().find(|m| m.id == id).unwrap().text);
    // from the very start of the first line to its end
    let y = r.top() + 6.0;
    let (a, b) = (Pos2::new(r.left() + 1.0, y), Pos2::new(r.right() - 1.0, y));
    frame(&ctx, &mut app, vec![Event::PointerMoved(a)]);
    frame(&ctx, &mut app, vec![press(a, true)]);
    for k in 1..=6 {
        let p = a + (b - a) * (k as f32 / 6.0);
        frame(&ctx, &mut app, vec![Event::PointerMoved(p)]);
    }
    frame(&ctx, &mut app, vec![press(b, false)]);
    let o = frame(&ctx, &mut app, vec![Event::Copy]);
    let got = copied(&o);
    assert!(got.len() >= 6, "something was copied: {got:?}");
    assert!(text.contains(got.trim()), "what was copied ({got:?}) is the message's own words ({text:?})");
}

#[test]
fn the_copy_mark_on_a_message_copies_its_plain_text_and_quote_puts_it_in_the_box() {
    let (ctx, mut app) = room("david-room");
    app.board_open = false;
    settle(&ctx, &mut app);
    let (name, r) = spot_starting("msg-words:").unwrap();
    let id: u64 = name.trim_start_matches("msg-words:").parse().unwrap();
    let raw = app.channels[app.selected_channel].messages.iter().find(|m| m.id == id).unwrap().text.clone();
    // pointing at the message shows its marks
    frame(&ctx, &mut app, vec![Event::PointerMoved(r.center())]);
    frame(&ctx, &mut app, vec![Event::PointerMoved(r.center())]);
    let copy = spot("mark:Copy message").expect("a Copy mark while the message is pointed at");
    assert!(spot("mark:Quote in reply").is_some(), "and a Quote in reply mark");
    let got = click(&ctx, &mut app, copy.center());
    assert_eq!(got, crate::widgets::md_plain(&raw), "plain text, marks taken out");

    frame(&ctx, &mut app, vec![Event::PointerMoved(r.center())]);
    frame(&ctx, &mut app, vec![Event::PointerMoved(r.center())]);
    let quote = spot("mark:Quote in reply").unwrap();
    click(&ctx, &mut app, quote.center());
    assert!(app.channel_composer.starts_with("> "), "the box starts with the quote: {:?}", app.channel_composer);
}

fn first_note(app: &crate::model::App) -> crate::board::Note {
    app.channels[app.selected_channel].board[0].clone()
}

#[test]
fn a_board_note_copies_and_edits_in_place_enter_saves_and_esc_cancels() {
    let (ctx, mut app) = room("david-room");
    settle(&ctx, &mut app);
    let n = first_note(&app);
    let card = spot(&format!("note-card:{}", n.id)).expect("the note is on the board");

    // Copy
    frame(&ctx, &mut app, vec![Event::PointerMoved(card.center())]);
    frame(&ctx, &mut app, vec![Event::PointerMoved(card.center())]);
    let copy = spot("mark:Copy note").expect("Copy shows on a pointed-at note");
    assert!(spot("mark:Edit note").is_some(), "and Edit");
    assert_eq!(click(&ctx, &mut app, copy.center()), n.text);

    // Edit, type, Esc: nothing changes
    frame(&ctx, &mut app, vec![Event::PointerMoved(card.center())]);
    frame(&ctx, &mut app, vec![Event::PointerMoved(card.center())]);
    let edit = spot("mark:Edit note").unwrap();
    click(&ctx, &mut app, edit.center());
    assert!(app.board_ui.editing.is_some(), "the note opens for editing");
    settle(&ctx, &mut app);
    frame(&ctx, &mut app, vec![Event::Text(" draft".into())]);
    frame(&ctx, &mut app, vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    settle(&ctx, &mut app);
    assert!(app.board_ui.editing.is_none(), "Esc closes the edit");
    assert_eq!(first_note(&app).text, n.text, "Esc keeps the words as they were");

    // Edit, Shift+Enter makes a new line, type, Enter saves
    app.board_ui.editing = Some((n.id, n.text.clone()));
    settle(&ctx, &mut app);
    frame(&ctx, &mut app, vec![Event::Key { key: Key::End, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
    frame(&ctx, &mut app, vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::SHIFT }]);
    frame(&ctx, &mut app, vec![Event::Text("Checked by David.".into())]);
    frame(&ctx, &mut app, vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    settle(&ctx, &mut app);
    let after = first_note(&app);
    assert!(app.board_ui.editing.is_none(), "Enter saves and closes");
    assert!(after.text.ends_with("\nChecked by David."), "the new line went in: {:?}", after.text);
    assert!(after.edited, "the note says you edited it");
    assert_eq!(after.by, n.by, "an agent's note keeps its author");
}

#[test]
fn copy_all_gives_the_board_as_markdown_by_column() {
    let (_, app) = room("david-room");
    let md = crate::board::as_markdown(&app.channels[app.selected_channel].board, None);
    assert!(md.starts_with("## Ideas\n\n- Lark's suggested programme"), "{md}");
    assert!(md.contains("## Next\n\n- Next step"), "{md}");
    let next = crate::board::as_markdown(&app.channels[app.selected_channel].board, Some(crate::board::Column::Next));
    assert!(!next.contains("##") && next.contains("- Short note"), "{next}");
}

#[test]
fn the_new_marks_have_names_voiceover_can_read() {
    let (ctx, mut app) = room("david-room");
    ctx.enable_accesskit();
    settle(&ctx, &mut app);
    let n = first_note(&app);
    let card = spot(&format!("note-card:{}", n.id)).unwrap();
    let (_, words) = spot_starting("msg-words:").unwrap();
    let mut names = Vec::new();
    for p in [card.center(), words.center()] {
        frame(&ctx, &mut app, vec![Event::PointerMoved(p)]);
        let o = frame(&ctx, &mut app, vec![Event::PointerMoved(p)]);
        if let Some(t) = o.platform_output.accesskit_update {
            names.extend(t.nodes.iter().filter_map(|(_, n)| n.name().map(|s| s.to_string())));
        }
    }
    for want in ["Copy note", "Edit note", "Copy message", "Quote in reply", "Copy the whole board as markdown"] {
        assert!(names.iter().any(|n| n == want), "a control named {want:?}");
    }
}

#[test]
fn a_room_scrolled_to_its_newest_line_shows_no_cut_glyphs_under_the_header() {
    // the list's top edge is covered, solid, before anything can show there
    for size in [Vec2::new(980.0, 640.0), Vec2::new(1300.0, 860.0), Vec2::new(1440.0, 900.0)] {
        let (ctx, mut app) = room("david-room");
        // a narrow window shows the board or the talk, not both
        app.board_open = false;
        let ci = app.selected_channel;
        let base = app.channels[ci].messages[0].clone();
        for k in 0..40 {
            let mut m = base.clone();
            m.id = 50_000 + k;
            m.text = format!("Line {k}: every outbound offer warm, and a longer sentence so the row wraps over two lines.");
            app.channels[ci].messages.push(m);
        }
        let mut o = None;
        for _ in 0..5 {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
            crate::work::SPOTS.with(|s| s.borrow_mut().clear());
            o = Some(ctx.run(input, |ctx| crate::shell::shell(ctx, &mut app)));
        }
        let o = o.unwrap();
        let fade = spot("list-fade").expect("the list has a covered top edge");
        let band = Rect::from_min_size(fade.min, Vec2::new(fade.width(), 6.0));
        // the cover is drawn after every message text that reaches into it
        let cover_at = o
            .shapes
            .iter()
            .rposition(|c| matches!(&c.shape, egui::Shape::Mesh(m) if m.vertices.iter().all(|v| v.color.a() == 255) && { let b = m.calc_bounds(); b.contains_rect(band.shrink(0.5)) }))
            .expect("a solid cover over the list's top edge");
        for (k, c) in o.shapes.iter().enumerate() {
            if let egui::Shape::Text(t) = &c.shape {
                let r = t.visual_bounding_rect().intersect(c.clip_rect);
                if r.intersects(band) && t.galley.text().starts_with("Line ") {
                    assert!(k < cover_at, "at {size:?} a message line ({:?}) is drawn over the list's top edge", t.galley.text());
                }
            }
        }
    }
}

fn work_job(app: &crate::model::App, qid: u64) -> crate::model::QueueItem {
    app.agents.iter().flat_map(|a| a.queue.iter()).find(|q| q.id == qid).unwrap().clone()
}

fn drag_copy(ctx: &egui::Context, app: &mut crate::model::App, r: Rect) -> String {
    let y = r.top() + 6.0;
    let (a, b) = (Pos2::new(r.left() + 1.0, y), Pos2::new(r.right() - 1.0, y));
    frame(ctx, app, vec![Event::PointerMoved(a)]);
    frame(ctx, app, vec![press(a, true)]);
    for k in 1..=6 {
        frame(ctx, app, vec![Event::PointerMoved(a + (b - a) * (k as f32 / 6.0))]);
    }
    frame(ctx, app, vec![press(b, false)]);
    copied(&frame(ctx, app, vec![Event::Copy]))
}

#[test]
fn work_cards_answers_errors_and_details_can_be_selected_and_copied_whole() {
    let (ctx, mut app) = room("work");
    settle(&ctx, &mut app);
    let mut done = Vec::new();
    crate::work::SPOTS.with(|s| for (n, r) in s.borrow().iter() {
        if let Some(q) = n.strip_prefix("done-words:") { done.push((q.parse::<u64>().unwrap(), *r)); }
    });
    assert!(!done.is_empty(), "Done shows an answer or an error");
    let mut saw_error = false;
    let mut saw_answer = false;
    for (qid, r) in done {
        let q = work_job(&app, qid);
        settle(&ctx, &mut app);
        // the words on the card can be dragged over and copied
        let picked = drag_copy(&ctx, &mut app, r);
        assert!(picked.trim().len() >= 4, "drag-select copies the card's words: {picked:?}");
        settle(&ctx, &mut app);
        // Copy takes the whole text, not the lines the card has room for
        // (the windows over the board push the cards lower: scroll the
        // column so the card's Copy is in sight, as a person would)
        let c = spot(&format!("copy-done:{qid}")).expect("a Copy on the card");
        let wheel = Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -(c.bottom() - SIZE.y * 0.6).max(0.0)), modifiers: Default::default() };
        frame(&ctx, &mut app, vec![Event::PointerMoved(c.center()), wheel]);
        settle(&ctx, &mut app);
        let c = spot(&format!("copy-done:{qid}")).expect("a Copy on the card");
        let got = click(&ctx, &mut app, c.center());
        match &q.error {
            Some(e) => { saw_error = true; assert_eq!(&got, e); }
            None => { saw_answer = true; assert_eq!(got, crate::widgets::md_plain(&q.answer)); }
        }
    }
    assert!(saw_error || saw_answer);
}

#[test]
fn a_failed_job_and_a_question_card_have_named_copy_buttons() {
    let (ctx, mut app) = room("work");
    // one failed job and one answered one, so both kinds show
    let i = 0;
    let mut f = app.agents[i].queue.iter().find(|q| q.error.is_none()).cloned().unwrap_or_else(|| app.agents[i].queue[0].clone());
    f.id = 777_001;
    f.state = crate::model::QueueState::Done;
    f.error = Some("The run stopped: the model said the request was too long (413). Try a shorter note.".into());
    f.ended = crate::routines::now();
    app.agents[i].queue.push(f.clone());
    ctx.enable_accesskit();
    settle(&ctx, &mut app);
    let c = spot("copy-done:777001").expect("the failed job has Copy error");
    assert_eq!(click(&ctx, &mut app, c.center()), f.error.clone().unwrap());
    let o = frame(&ctx, &mut app, vec![]);
    let names: Vec<String> = o.platform_output.accesskit_update.map(|t| t.nodes.iter().filter_map(|(_, n)| n.name().map(|s| s.to_string())).collect()).unwrap_or_default();
    assert!(names.iter().any(|n| n == "Copy error"), "VoiceOver reads Copy error");
    let needs = crate::work::SPOTS.with(|s| s.borrow().iter().any(|(n, _)| n.starts_with("copy-need:")));
    if needs {
        assert!(names.iter().any(|n| n == "Copy details"), "VoiceOver reads Copy details");
    }
}

#[test]
fn reply_on_a_comment_in_the_note_sheet_answers_in_its_thread() {
    let (ctx, mut app) = room("room-note");
    settle(&ctx, &mut app);
    let ci = app.selected_channel;
    let note = app.board_ui.reading.expect("a note is open");
    let first = app.channels[ci].board.iter().find(|n| n.id == note).unwrap().comments[0].clone();
    let r = spot(&format!("comment:{}", first.id)).expect("the comment is drawn");
    frame(&ctx, &mut app, vec![Event::PointerMoved(r.center())]);
    frame(&ctx, &mut app, vec![Event::PointerMoved(r.center())]);
    let reply = spot("mark:Reply to this comment").expect("Reply shows on a pointed-at comment");
    click(&ctx, &mut app, reply.center());
    assert_eq!(app.board_ui.reply_to, Some((note, first.id)));
    settle(&ctx, &mut app);
    frame(&ctx, &mut app, vec![Event::Text("Fair point.".into())]);
    frame(&ctx, &mut app, vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    settle(&ctx, &mut app);
    let n = app.channels[ci].board.iter().find(|n| n.id == note).unwrap();
    let last = n.comments.last().unwrap();
    assert_eq!((last.text.as_str(), last.reply_to), ("Fair point.", Some(first.id)));
    assert!(app.board_ui.reply_to.is_none());
}

#[test]
fn discuss_this_note_starts_from_the_note_sheet_and_stops_from_it() {
    let (ctx, mut app) = room("room-note");
    let ci = app.selected_channel;
    for m in app.channels[ci].members.clone() {
        if let Some(a) = app.agents.iter_mut().find(|a| a.id == m) {
            a.provider = crate::providers::Provider::Claude;
        }
    }
    settle(&ctx, &mut app);
    let note = app.board_ui.reading.expect("a note is open");
    // Discuss waits behind the note's "..." menu
    settle(&ctx, &mut app);
    let more = spot("note-more").expect("the note's ... menu");
    click(&ctx, &mut app, more.center());
    settle(&ctx, &mut app);
    let b = spot("discuss").expect("Discuss this note is offered");
    click(&ctx, &mut app, b.center());
    settle(&ctx, &mut app);
    assert!(app.board_ui.discuss_pick.as_ref().is_some_and(|p| p.0 == note && p.1.len() >= 2), "{:?}", app.board_ui.discuss_pick);
    let s = spot("discuss-start").expect("Start shows");
    click(&ctx, &mut app, s.center());
    settle(&ctx, &mut app);
    let d = app.channels[ci].board.iter().find(|n| n.id == note).unwrap().discussion.clone().expect("it started");
    assert!(d.live());
    assert!(!app.discussions_in(ci).is_empty(), "the room shows who's discussing");
    let stop = spot("discuss-stop").expect("Stop shows while they discuss");
    click(&ctx, &mut app, stop.center());
    settle(&ctx, &mut app);
    let d = app.channels[ci].board.iter().find(|n| n.id == note).unwrap().discussion.clone().unwrap();
    assert_eq!(d.state, crate::talk::DiscussState::Stopped);
}
