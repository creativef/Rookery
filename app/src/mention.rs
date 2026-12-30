//! @mentions in a room: one parser for routing, highlighting and the
//! suggestion list, so a highlighted name is always one that gets the
//! message, and the composer that offers members as you type.

use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{Color32, Key, Vec2};

/// A room member as mentions see it.
#[derive(Clone, Debug, PartialEq)]
pub struct Who {
    pub id: u64,
    /// Without the "@", as stored ("lark-chair-of-chess").
    pub handle: String,
    pub name: String,
    pub seed: u64,
    pub palette: usize,
}

/// What a mention points at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Member(u64),
    Everyone,
}

/// One mention in a text: its byte range (the "@" included) and who.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub target: Target,
}

pub fn members_of(app: &crate::model::App, ci: usize) -> Vec<Who> {
    let Some(ch) = app.channels.get(ci) else { return Vec::new() };
    ch.members
        .iter()
        .filter_map(|m| app.agent_by_id(*m))
        .map(|a| Who { id: a.id, handle: a.handle.trim().trim_start_matches('@').to_string(), name: a.name.trim().to_string(), seed: a.seed, palette: a.palette })
        .collect()
}

fn handle_char(c: char) -> bool {
    c.is_alphanumeric() || c == '-' || c == '_' || c == '.'
}

/// Every mention in `text`: "@handle", "@everyone", or "@Full Name" (the
/// longest name that fits), each ending where a word ends. Case is ignored.
pub fn find(text: &str, members: &[Who]) -> Vec<Found> {
    let lower = text.to_lowercase();
    // lower-casing can change byte lengths for some scripts: then use the text as is
    let hay = if lower.len() == text.len() { lower.as_str() } else { text };
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(at) = hay[i..].find('@').map(|k| k + i) {
        // an @ inside a word (an email address) is not a mention
        let before_ok = hay[..at].chars().next_back().is_none_or(|c| !handle_char(c));
        let rest = &hay[at + 1..];
        let ends = |len: usize| rest[len..].chars().next().is_none_or(|c| !handle_char(c));
        let mut hit: Option<(usize, Target)> = None;
        if before_ok {
            let word_len = rest.find(|c: char| !handle_char(c)).unwrap_or(rest.len());
            let word = rest[..word_len].trim_end_matches('.');
            if word == "everyone" {
                hit = Some((word.len(), Target::Everyone));
            } else if let Some(m) = members.iter().find(|m| !m.handle.is_empty() && m.handle.to_lowercase() == word) {
                hit = Some((word.len(), Target::Member(m.id)));
            }
            // a full name, spaces and all: the longest one that fits
            let mut best: Option<(usize, u64)> = None;
            for m in members {
                let n = m.name.to_lowercase();
                if !n.is_empty() && rest.starts_with(&n) && ends(n.len()) && best.is_none_or(|(l, _)| n.len() > l) {
                    best = Some((n.len(), m.id));
                }
            }
            if let Some((l, id)) = best {
                if hit.is_none_or(|(hl, _)| l > hl) {
                    hit = Some((l, Target::Member(id)));
                }
            }
        }
        match hit {
            Some((len, target)) => {
                out.push(Found { start: at, end: at + 1 + len, target });
                i = at + 1 + len;
            }
            None => i = at + 1,
        }
    }
    out
}

/// The mentions a message opens with, one after another: `Ok(None)` when it
/// doesn't open with "@", `Err(word)` for an opening "@word" that is no member.
pub fn leading(text: &str, members: &[Who]) -> Result<Option<Vec<Target>>, String> {
    let found = find(text, members);
    let mut out = Vec::new();
    let mut pos = 0;
    loop {
        let rest = &text[pos..];
        let skip = rest.len() - rest.trim_start().len();
        pos += skip;
        if !text[pos..].starts_with('@') {
            break;
        }
        match found.iter().find(|f| f.start == pos) {
            Some(f) => {
                out.push(f.target);
                pos = f.end;
                // "@lark, @wilma:" — punctuation between them is fine
                while text[pos..].starts_with([',', ':', ';']) {
                    pos += 1;
                }
            }
            None => {
                let word: String = text[pos + 1..].chars().take_while(|c| handle_char(*c)).collect();
                return Err(word.trim_end_matches('.').to_lowercase());
            }
        }
    }
    Ok(if out.is_empty() { None } else { Some(out) })
}

// ------------------------------------------------------------------ suggestions

/// The "@query" being typed just before the caret, as (start of "@", query).
pub fn typing(text: &str, caret: usize) -> Option<(usize, String)> {
    let caret = caret.min(text.len());
    if !text.is_char_boundary(caret) {
        return None;
    }
    let head = &text[..caret];
    let at = head.rfind('@')?;
    let q = &head[at + 1..];
    let before_ok = head[..at].chars().next_back().is_none_or(|c| c.is_whitespace() || "([{\"'".contains(c));
    // a query is one word: once a space is typed the list goes away
    (before_ok && q.chars().all(handle_char)).then(|| (at, q.to_string()))
}

/// Members (and everyone) that fit what was typed, best first: a name or
/// handle that starts with it, then a word of the name that does, then the
/// first letters of its words ("lcc" finds "Lark Chair of chess").
pub fn suggest(members: &[Who], query: &str) -> Vec<Option<Who>> {
    let q = query.to_lowercase();
    let score = |name: &str, handle: &str| -> Option<u8> {
        let (n, h) = (name.to_lowercase(), handle.to_lowercase());
        if q.is_empty() || n.starts_with(&q) || h.starts_with(&q) {
            Some(0)
        } else if n.split_whitespace().chain(h.split(['-', '_', '.'])).any(|w| w.starts_with(&q)) {
            Some(1)
        } else {
            // first letters of the words, in order: "lcc" is Lark Chair of chess
            let initials: String = n.split_whitespace().filter_map(|w| w.chars().next()).collect();
            let mut it = initials.chars();
            (q.chars().count() > 1 && q.chars().all(|c| it.any(|x| x == c))).then_some(2)
        }
    };
    let mut list: Vec<(u8, Option<Who>)> = members.iter().filter_map(|m| score(&m.name, &m.handle).map(|s| (s, Some(m.clone())))).collect();
    list.sort_by_key(|(s, _)| *s);
    if members.len() > 1 && (q.is_empty() || "everyone".starts_with(&q)) {
        list.push((3, None));
    }
    list.into_iter().map(|(_, w)| w).collect()
}

/// Put `who`'s token in place of the "@query" at `at..caret`. Returns the new
/// text and where the caret goes (after the token and one space).
pub fn pick(text: &str, at: usize, caret: usize, who: &Option<Who>) -> (String, usize) {
    let token = match who {
        Some(w) if !w.handle.is_empty() => format!("@{}", w.handle),
        Some(w) => format!("@{}", w.name),
        None => "@everyone".to_string(),
    };
    let rest = &text[caret.min(text.len())..];
    let space = if rest.starts_with(' ') { "" } else { " " };
    let out = format!("{}{token}{space}{rest}", &text[..at]);
    (out, at + token.len() + 1)
}

/// With the caret right after a mention (or after it and one space), the
/// range Backspace takes away: the whole token.
pub fn token_before(text: &str, caret: usize, members: &[Who]) -> Option<(usize, usize)> {
    find(text, members).into_iter().find(|f| f.end == caret || (f.end + 1 == caret && text[f.end..].starts_with(' '))).map(|f| (f.start, caret))
}

// ------------------------------------------------------------------ drawing

/// A member's colour for their mention, readable on the theme.
pub fn tint(members: &[Who], t: Target) -> Color32 {
    match t {
        Target::Member(id) => members.iter().find(|m| m.id == id).map(|m| crate::theme::legible(crate::faces::color(m.palette))).unwrap_or(crate::theme::IRIS()),
        Target::Everyone => crate::theme::legible(crate::theme::AMBER()),
    }
}

/// The text laid out with its mentions highlighted.
pub fn layout(text: &str, members: &[Who], font: egui::FontId, color: Color32, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut pos = 0;
    for f in find(text, members) {
        job.append(&text[pos..f.start], 0.0, TextFormat::simple(font.clone(), color));
        let c = tint(members, f.target);
        job.append(&text[f.start..f.end], 0.0, TextFormat { font_id: font.clone(), color: c, background: crate::theme::tinted(c, 34), ..Default::default() });
        pos = f.end;
    }
    job.append(&text[pos..], 0.0, TextFormat::simple(font, color));
    job.wrap.max_width = wrap;
    job
}

/// What the composer did this frame.
#[derive(Default, Debug, PartialEq)]
pub struct Outcome {
    /// Enter (or Cmd+Enter in that mode) was pressed with no list open.
    pub send: bool,
}

/// Which entry of the list is chosen, and whether Esc closed it for this "@".
#[derive(Clone, Default)]
struct ListState {
    sel: usize,
    closed_at: Option<usize>,
    /// Where the list was last frame: its "@", the caret, and its rect. A
    /// mouse press on the list takes the focus from the box, so the list
    /// stays open from this until the click lands.
    held: Option<(usize, usize, egui::Rect)>,
    /// Bring the chosen row into view (after Up/Down).
    reveal: bool,
    /// How far the list is scrolled.
    offset: f32,
}

/// A message box that knows mentions: highlights them, offers members as
/// "@..." is typed (Up/Down, Enter or Tab, Esc, click), and takes a whole
/// token back with Backspace.
pub fn composer(ui: &mut egui::Ui, id: egui::Id, text: &mut String, members: &[Who], hint: &str, width: f32, cmd_mode: bool) -> Outcome {
    let edit_id = id.with("edit");
    let state_id = id.with("list");
    let mut st: ListState = ui.data(|d| d.get_temp(state_id)).unwrap_or_default();
    let caret_now = egui::TextEdit::load_state(ui.ctx(), edit_id).and_then(|s| s.cursor.char_range()).map(|r| r.primary.index);
    let caret_b = caret_now.map(|c| text.char_indices().nth(c).map(|(b, _)| b).unwrap_or(text.len()));
    let focused = ui.memory(|m| m.has_focus(edit_id));
    let mut open = caret_b.and_then(|c| typing(text, c)).filter(|(at, _)| focused && st.closed_at != Some(*at));
    // the box lost the focus to a press on the list: keep the list for the click
    let mut caret_b = caret_b;
    if !focused {
        if let Some((at, c, r)) = st.held {
            let on_list = ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()).is_some_and(|p| r.contains(p)) || i.pointer.press_origin().is_some_and(|p| r.contains(p)));
            if on_list {
                open = typing(text, c).filter(|(a, _)| *a == at);
                caret_b = Some(c);
            }
        }
    }
    st.held = None;
    let list = open.as_ref().map(|(_, q)| suggest(members, q)).unwrap_or_default();
    let mut out = Outcome::default();
    let mut new_caret: Option<usize> = None;

    // keys go to the list before the text box sees them
    if focused {
        if let (Some((at, _)), false) = (&open, list.is_empty()) {
            let (up, down, choose, esc) = ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, Key::Enter) || i.consume_key(egui::Modifiers::NONE, Key::Tab),
                    i.consume_key(egui::Modifiers::NONE, Key::Escape),
                )
            });
            st.sel = st.sel.min(list.len() - 1);
            if up {
                st.sel = (st.sel + list.len() - 1) % list.len();
            }
            if down {
                st.sel = (st.sel + 1) % list.len();
            }
            st.reveal |= up || down;
            if esc {
                st.closed_at = Some(*at);
            }
            if choose {
                let (t, c) = pick(text, *at, caret_b.unwrap_or(text.len()), &list[st.sel]);
                *text = t;
                new_caret = Some(c);
                st = ListState::default();
            }
        } else {
            // Backspace right after a mention takes the whole token
            if let Some(c) = caret_b {
                if ui.input(|i| i.key_pressed(Key::Backspace) && i.modifiers.is_none()) {
                    if let Some((s, e)) = token_before(text, c, members) {
                        ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Backspace));
                        text.replace_range(s..e, "");
                        new_caret = Some(s);
                    }
                }
            }
            let send = ui.input_mut(|i| {
                if cmd_mode {
                    i.consume_key(egui::Modifiers::COMMAND, Key::Enter)
                } else {
                    i.consume_key(egui::Modifiers::NONE, Key::Enter)
                }
            });
            out.send = send;
        }
    }

    let font = crate::theme::text_font(12.5);
    let col = crate::theme::CREAM();
    let ms = members.to_vec();
    let mut layouter = move |ui: &egui::Ui, s: &str, wrap: f32| ui.fonts(|f| f.layout_job(layout(s, &ms, font.clone(), col, wrap)));
    let mut output = egui::TextEdit::multiline(text)
        .id(edit_id)
        .desired_rows(1)
        .desired_width(width)
        .frame(false)
        .hint_text(hint)
        .font(crate::theme::text_font(12.5))
        .layouter(&mut layouter)
        .show(ui);
    crate::work::spot_pub("composer".into(), output.response.rect);
    crate::widgets::name_text(ui, &output.response, hint);
    if let Some(b) = new_caret {
        let chars = text[..b.min(text.len())].chars().count();
        output.state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(chars))));
        output.state.clone().store(ui.ctx(), edit_id);
        ui.memory_mut(|m| m.request_focus(edit_id));
    }

    // the list, just above the caret
    if let (Some(_), false, true) = (&open, list.is_empty(), new_caret.is_none()) {
        let caret_rect = output
            .cursor_range
            .map(|r| output.galley.pos_from_cursor(&r.primary).translate(output.galley_pos.to_vec2()))
            .unwrap_or(output.response.rect);
        let (name_f, handle_f) = (crate::theme::text_font(15.0), crate::theme::text_font(14.0));
        // one line a member: the face, the name, the handle after it
        let row_h = ui.fonts(|f| f.row_height(&name_f)) + 16.0;
        let screen = ui.ctx().screen_rect();
        // as wide as names need, up to the box
        let w = output.response.rect.width().clamp(240.0, 380.0);
        let left = caret_rect.left().min(output.response.rect.right() - w).min(screen.right() - w - 8.0).max(screen.left() + 4.0);
        // the list's bottom edge sits just above the message box, whatever its height
        let bottom = output.response.rect.top().min(caret_rect.top()) - 18.0;
        // about six rows, and never taller than at the usual text size: with
        // large text it scrolls rather than climbing over the room's header
        let ceiling = ui.ctx().data(|d| d.get_temp::<f32>(egui::Id::new("room_header_bottom"))).unwrap_or(screen.top() + 16.0).max(screen.top() + 16.0);
        let max_h = (row_h * 6.5).min(300.0).min(bottom - ceiling - 12.0).max(row_h * 2.0);
        let pos = egui::pos2(left, bottom);
        let mut picked: Option<usize> = None;
        let reveal = std::mem::take(&mut st.reveal);
        let area = egui::Area::new(id.with("popup")).sense(crate::widgets::BLOCK).order(egui::Order::Foreground).pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(pos).show(ui.ctx(), |ui| {
            crate::theme::float_frame().rounding(egui::Rounding::same(12.0)).inner_margin(egui::Margin::same(6.0)).show(ui, |ui| {
                ui.set_width(w - 10.0);
                // the height is set, not remembered: it fits the rows, up to max_h
                let list_h = (row_h * list.len() as f32).min(max_h);
                let mut sa = egui::ScrollArea::vertical().drag_to_scroll(false).id_salt(id.with("scroll")).min_scrolled_height(list_h).max_height(list_h).auto_shrink([false, false]);
                if reveal {
                    // keep the chosen row in view
                    let (top, bot) = (st.sel as f32 * row_h, (st.sel + 1) as f32 * row_h);
                    if top < st.offset {
                        st.offset = top;
                    } else if bot > st.offset + max_h {
                        st.offset = bot - max_h;
                    }
                    sa = sa.vertical_scroll_offset(st.offset);
                }
                let shown = sa.show(ui, |ui| { crate::widgets::follow_focus(ui);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (k, who) in list.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), egui::Sense::click());
                        let spoken = match who { Some(w) => format!("{}, {}", w.name, w.handle), None => "everyone in the room".to_string() };
                        crate::widgets::named(ui, &resp, egui::WidgetType::SelectableLabel, &spoken, Some(k == st.sel));
                        crate::work::spot_pub(format!("mention-row:{k}:{}", who.as_ref().map(|w| w.name.as_str()).unwrap_or("everyone")), r);
                        let p = ui.painter();
                        let hover = resp.hovered();
                        if k == st.sel || hover {
                            p.rect_filled(r.shrink2(Vec2::new(0.0, 1.0)), 8.0, crate::theme::wash(if k == st.sel { 26 } else { 14 }));
                        }
                        if hover {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let face = egui::Rect::from_min_size(egui::pos2(r.left() + 6.0, r.center().y - 12.0), Vec2::splat(24.0));
                        let (name, handle) = match who {
                            Some(m) => {
                                crate::home::face(ui, face, m.seed, m.palette, false);
                                
                                (m.name.clone(), format!("@{}", m.handle))
                            }
                            None => {
                                p.circle_filled(face.center(), 11.0, crate::theme::tinted(crate::theme::AMBER(), 60));
                                p.text(face.center(), egui::Align2::CENTER_CENTER, "@", crate::theme::text_font(12.0), crate::theme::legible(crate::theme::AMBER()));
                                ("Everyone in the room".to_string(), "@everyone".to_string())
                            }
                        };
                        // the name, then the handle in fog; the handle is cut first
                        let x = face.right() + 10.0;
                        let room = r.right() - x - 8.0;
                        let p = ui.painter();
                        let line = |t: &str, f: &egui::FontId, c: Color32, max: f32| {
                            let mut job = LayoutJob::single_section(t.to_string(), TextFormat::simple(f.clone(), c));
                            job.wrap = egui::text::TextWrapping { max_width: max.max(10.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
                            p.layout_job(job)
                        };
                        let g1 = line(&name, &name_f, crate::theme::CREAM(), room);
                        let rest = room - g1.size().x - 8.0;
                        let y = r.center().y - g1.size().y / 2.0;
                        let w1 = g1.size().x;
                        p.galley(egui::pos2(x, y), g1, crate::theme::CREAM());
                        if rest > 30.0 {
                            let g2 = line(&handle, &handle_f, crate::theme::FOG(), rest);
                            let y2 = r.center().y - g2.size().y / 2.0;
                            p.galley(egui::pos2(x + w1 + 8.0, y2), g2, crate::theme::FOG());
                        }
                        if resp.clicked() {
                            picked = Some(k);
                        }
                    }
                });
                st.offset = shown.state.offset.y;
                crate::work::spot_pub("mention-list".into(), shown.inner_rect);
            });
        });
        if let (Some((at, _)), Some(c)) = (&open, caret_b) {
            st.held = Some((*at, c, area.response.rect));
        }
        if let Some(k) = picked {
            if let (Some((at, _)), Some(c)) = (&open, caret_b) {
                let (t, nc) = pick(text, *at, c, &list[k]);
                *text = t;
                let chars = text[..nc.min(text.len())].chars().count();
                let mut s = output.state.clone();
                s.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(chars))));
                s.store(ui.ctx(), edit_id);
                ui.memory_mut(|m| m.request_focus(edit_id));
                st = ListState::default();
            }
        }
    }
    if open.is_none() {
        st.sel = 0;
    }
    ui.data_mut(|d| d.insert_temp(state_id, st));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people() -> Vec<Who> {
        vec![
            Who { id: 1, handle: "lark-chair-of-chess".into(), name: "Lark Chair of chess".into(), seed: 1, palette: 0 },
            Who { id: 2, handle: "wilma".into(), name: "Wilma Bookkeeper".into(), seed: 2, palette: 1 },
            Who { id: 3, handle: "lark".into(), name: "Larkin".into(), seed: 3, palette: 2 },
        ]
    }

    #[test]
    fn handles_names_with_spaces_and_everyone_are_found_and_nothing_else() {
        let p = people();
        let f = find("@lark-chair-of-chess and @Wilma Bookkeeper, @everyone; mail me@wilma.example @nobody @Lark", &p);
        let who: Vec<Target> = f.iter().map(|x| x.target).collect();
        assert_eq!(who, vec![Target::Member(1), Target::Member(2), Target::Everyone, Target::Member(3)]);
        assert_eq!(&"@lark-chair-of-chess and"[f[0].start..f[0].end], "@lark-chair-of-chess");
        // the full name wins over a shorter handle that it starts with
        let f = find("@Lark Chair of chess please", &p);
        assert_eq!((f[0].target, f[0].end), (Target::Member(1), "@Lark Chair of chess".len()));
    }

    #[test]
    fn leading_mentions_read_names_with_spaces_and_refuse_strangers() {
        let p = people();
        assert_eq!(leading("@Lark Chair of chess, @wilma: go", &p), Ok(Some(vec![Target::Member(1), Target::Member(2)])));
        assert_eq!(leading("hello @wilma", &p), Ok(None));
        assert_eq!(leading("@nobody hi", &p), Err("nobody".into()));
    }

    #[test]
    fn typing_at_lar_offers_lark_first_and_picking_inserts_the_handle() {
        let p = people();
        let (at, q) = typing("hey @Lar", 8).unwrap();
        assert_eq!((at, q.as_str()), (4, "Lar"));
        let s = suggest(&p, &q);
        assert_eq!(s[0].as_ref().unwrap().id, 1, "{s:?}");
        assert!(typing("hey @Lark Chair", 15).is_none(), "a space ends the query");
        assert!(typing("me@lar", 6).is_none(), "an email is not a mention");
        let (t, c) = pick("hey @Lar", 4, 8, &s[0]);
        assert_eq!(t, "hey @lark-chair-of-chess ");
        assert_eq!(c, t.len());
        // fuzzy: first letters
        assert_eq!(suggest(&p, "lcc")[0].as_ref().unwrap().id, 1);
        // only names that really fit: "Lar" is not in "Wilma Bookkeeper"
        let ids: Vec<u64> = suggest(&p, "Lar").iter().flatten().map(|w| w.id).collect();
        assert_eq!(ids, vec![1, 3]);
        assert!(suggest(&p, "ev").iter().any(|w| w.is_none()), "@everyone is offered");
    }

    #[test]
    fn backspace_after_a_token_takes_the_whole_token() {
        let p = people();
        let t = "hi @wilma ";
        assert_eq!(token_before(t, t.len(), &p), Some((3, t.len())));
        assert_eq!(token_before(t, 9, &p), Some((3, 9)));
        assert_eq!(token_before("hi @wil", 7, &p), None);
    }

    #[test]
    fn the_highlight_covers_exactly_the_mentions() {
        let p = people();
        let job = layout("ask @wilma now", &p, egui::FontId::proportional(12.0), Color32::WHITE, 300.0);
        let parts: Vec<(&str, bool)> = job.sections.iter().map(|s| (&job.text[s.byte_range.clone()], s.format.background != Color32::TRANSPARENT)).collect();
        assert_eq!(parts, vec![("ask ", false), ("@wilma", true), (" now", false)]);
    }
}
