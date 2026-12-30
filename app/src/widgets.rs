// Rookery — small shared pieces of the interface.

use egui::{Align, Color32, Layout, Rect, RichText, Stroke, Ui, Vec2};

use crate::icons::{draw, Icon};
use crate::model::{fmt_k, Speaker};
use crate::theme::*;

/// A pill with an icon and a label.
/// In a wrapping row, start a new line first when the framed piece `add`
/// draws won't fit on this one. A frame can't tell the row its width before
/// it's drawn, so its width is kept from the last frame; the first time
/// (or when it changes) the frame is laid out again before it's shown.
pub fn whole<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> egui::InnerResponse<R>) -> egui::InnerResponse<R> {
    if !ui.layout().main_wrap {
        return add(ui);
    }
    let key = ui.next_auto_id().with("whole_width");
    let known = ui.ctx().data(|d| d.get_temp::<f32>(key));
    if let Some(w) = known {
        // (in a wrapping row, available_width is the whole row)
        let left = ui.max_rect().right() - ui.cursor().min.x;
        if ui.cursor().min.x > ui.max_rect().left() + 0.5 && left < w {
            ui.end_row();
        }
    }
    let r = add(ui);
    let w = r.response.rect.width();
    if known.map_or(true, |k| (k - w).abs() > 0.5) {
        ui.ctx().data_mut(|d| d.insert_temp(key, w));
        ui.ctx().request_discard("a framed piece was measured");
    }
    r
}

/// How wide `text` is at `size`, on one line.
pub fn text_width(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.fonts(|f| f.layout_no_wrap(text.to_string(), egui::FontId::proportional(size), Color32::WHITE).size().x)
}

/// How wide `text` is in the heading face (names, titles), on one line.
pub fn strong_width(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.fonts(|f| f.layout_no_wrap(text.to_string(), egui::FontId::new(size, crate::theme::strong_family()), Color32::WHITE).size().x)
}

/// How wide `chip` will be, before it is drawn.
pub fn chip_width(ui: &Ui, icon: Option<Icon>, text: &str) -> f32 {
    16.0 + text_width(ui, text, crate::theme::ts(11.5)) + if icon.is_some() { 17.0 } else { 0.0 } + 2.0
}

pub fn chip(ui: &mut Ui, icon: Option<Icon>, text: &str, tint: Color32) -> egui::Response {
    whole(ui, |ui| pill_frame(tint)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if let Some(ic) = icon {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                    draw(ui.painter(), r, ic, tint, 0.75);
                }
                ui.label(RichText::new(text).color(tint).size(crate::theme::ts(11.5)));
            });
        }))
        .response
}

/// A pill that can be clicked (filters).
pub fn chip_click(ui: &mut Ui, icon: Option<Icon>, text: &str, tint: Color32, on: bool) -> bool {
    let id = ui.id().with(("chip_click", text));
    // hover and press read from last frame's response (the fill is drawn first)
    let (hov, down) = ui.ctx().read_response(id).map_or((false, false), |r| (r.hovered() || r.has_focus(), r.is_pointer_button_down_on()));
    // a filter is a word: the one in use in full ink and underlined, the
    // others quieter; no pill behind any of them
    let _ = tint;
    let col = if on || down { CREAM() } else if hov { CREAM() } else { FOG() };
    let res = whole(ui, |ui| egui::Frame::none()
        .inner_margin(egui::Margin::symmetric(4.0, 4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if let Some(ic) = icon {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                    draw(ui.painter(), r, ic, col, 0.75);
                }
                ui.label(RichText::new(text).color(col).size(crate::theme::ts(12.5)));
            });
        }))
        .response;
    if on {
        let r = res.rect;
        ui.painter().hline(r.x_range().shrink(4.0), r.bottom() - 1.0, Stroke::new(1.5_f32, CREAM()));
    }
    // its own id: a frame's response upgraded with .interact() is a Tab trap
    let res = ui.interact(res.rect, id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    named(ui, &res, egui::WidgetType::SelectableLabel, text, Some(on));
    res.clicked()
}

/// A ready-made message to send with one click: a full-width row in the
/// accent's tint, its words wrapping, a send arrow in front. Lifts on hover.
pub fn suggestion(ui: &mut Ui, text: &str) -> bool {
    let tint = FOG();
    let id = ui.id().with(("suggestion", text));
    let (hov, down) = ui.ctx().read_response(id).map_or((false, false), |r| (r.hovered() || r.has_focus(), r.is_pointer_button_down_on()));
    let res = egui::Frame::none()
        .fill(if down || hov { BG_CARD_HI() } else { Color32::TRANSPARENT })
        .rounding(egui::Rounding::same(crate::theme::R_INNER))
        .inner_margin(egui::Margin::symmetric(10.0, 7.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                draw(ui.painter(), r, Icon::Send, tint, 0.8);
                ui.add(egui::Label::new(RichText::new(text).color(crate::theme::CREAM()).size(crate::theme::ts(13.0))).wrap());
            });
        })
        .response;
    let res = ui.interact(res.rect, id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    named(ui, &res, egui::WidgetType::Button, &format!("Send: {text}"), None);
    res.clicked()
}

/// A small square icon tile with a tinted background.
pub fn icon_tile(ui: &mut Ui, icon: Icon, tint: Color32, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    tile_at(ui, rect, icon, tint);
    resp
}

pub fn tile_at(ui: &Ui, rect: Rect, icon: Icon, tint: Color32) {
    // the drawn mark on its own, never in a tinted square
    let s = rect.width().min(rect.height());
    let r = Rect::from_center_size(rect.center(), Vec2::splat(s));
    draw(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(s * 0.78)), icon, tint, 0.95);
}

/// A pill button that can be disabled, in our own style.
pub fn action(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    tint: Color32,
    enabled: bool,
) -> egui::Response {
    // ink words on a faint ground; only stop/error (CORAL) and "needs you"
    // (EMBER) keep their colour, so the accent isn't on every action
    let ink = if tint == CORAL() || tint == EMBER() { tint } else { CREAM() };
    crate::icons::glyph_button(ui, icon, label, ink, crate::theme::wash(if crate::theme::is_dark() { 16 } else { 12 }), enabled)
}

/// A menu opener that looks like `action`: the same fill, corners and
/// text size, so a header row has one button style.
pub fn action_menu<R>(ui: &mut Ui, label: &str, tint: Color32, add: impl FnOnce(&mut Ui) -> R) {
    let _ = tint;
    let b = egui::Button::new(RichText::new(label).color(CREAM()).size(crate::theme::ts(13.0)))
        .fill(crate::theme::wash(if crate::theme::is_dark() { 16 } else { 12 }))
        .stroke(Stroke::NONE)
        .rounding(R_INNER)
        .min_size(Vec2::new(0.0, crate::theme::ts(13.0) * 1.3 + 12.0));
    egui::menu::menu_custom_button(ui, b, add);
}

/// A text link: one style for every in-line action ("check again",
/// "Connect", "Cancel"). Accent ink so it reads as clickable, underlined
/// and with a hand cursor on hover.
pub fn quiet(ui: &mut Ui, label: &str) -> egui::Response {
    let r = ui.add(
        egui::Label::new(RichText::new(label).color(crate::theme::AMBER()).size(crate::theme::ts(12.5)))
            .sense(egui::Sense::click())
            .selectable(false)
            // one piece, never split across a wrapped row (a split link
            // leaves its second half as a control with no name)
            .extend(),
    );
    crate::widgets::named(ui, &r, egui::WidgetType::Button, label, None);
    if r.hovered() || r.has_focus() {
        let y = r.rect.bottom() - 1.0;
        ui.painter().hline(r.rect.x_range(), y, Stroke::new(1.0_f32, crate::theme::AMBER()));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A small "?" that shows an explanation on hover or focus, so the help is
/// there when wanted and out of the way otherwise.
pub fn help_dot(ui: &mut Ui, text: &str) -> egui::Response {
    let d = crate::theme::ts(15.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(d), egui::Sense::click());
    let on = resp.hovered() || resp.has_focus();
    let col = if on { crate::theme::AMBER() } else { FOG() };
    ui.painter().circle_stroke(r.center(), d / 2.0 - 1.0, Stroke::new(1.0_f32, col));
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "?", crate::theme::text_font(9.5), col);
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, "Explain", None);
    let resp = resp.on_hover_cursor(egui::CursorIcon::Help);
    if resp.has_focus() && !resp.hovered() {
        egui::show_tooltip_for(ui.ctx(), ui.layer_id(), resp.id.with("tip"), &resp.rect, |ui| {
            ui.set_max_width(280.0);
            ui.label(text);
        });
    }
    resp.on_hover_ui(|ui| {
        ui.set_max_width(280.0);
        ui.label(text);
    })
}

/// Same as `quiet`: an in-line action shown as a link.
pub fn link(ui: &mut Ui, label: &str) -> egui::Response {
    quiet(ui, label)
}

/// Section heading: a small caps label with a hairline.
pub fn section_label(ui: &mut Ui, text: &str) {
    // a heading in the serif, sentence case: no small caps, no rule
    ui.add_space(6.0);
    let mut c = text.chars();
    let shown: String = match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    };
    ui.label(RichText::new(shown).color(CREAM()).size(crate::theme::ts(14.0)).family(crate::theme::strong_family()));
}

/// A page title with a one-line subtitle.
pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.add_space(2.0);
    ui.label(RichText::new(title).color(CREAM()).size(crate::theme::ts(30.0)).family(crate::theme::strong_family()));
    if !subtitle.is_empty() {
        ui.add(egui::Label::new(RichText::new(subtitle).color(FOG()).size(crate::theme::ts(15.0))).wrap());
    }
    ui.add_space(8.0);
}

/// A compact statistic card: a big number over a small label. Its width
/// grows with the text size, so a big number never wraps.
pub fn stat_card(ui: &mut Ui, value: &str, label: &str, tint: Color32) {
    card_frame(BG_PANEL()).show(ui, |ui| {
        let big = ui.painter().layout_no_wrap(value.to_string(), crate::theme::heading_font(22.0), tint).size().x;
        let small = ui.painter().layout_no_wrap(label.to_string(), crate::theme::text_font(10.5), DIM()).size().x;
        ui.set_width(big.max(small).max(crate::theme::ts(12.0) * 9.0));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(value).color(tint).size(crate::theme::ts(22.0)).family(crate::theme::strong_family()).strong());
            ui.label(RichText::new(label).color(DIM()).size(crate::theme::ts(10.5)));
        });
    });
}

/// A quiet empty-state card.
pub fn empty_state(ui: &mut Ui, text: &str) {
    egui::Frame::none()
        .rounding(R_CARD)
        .inner_margin(egui::Margin::symmetric(14.0, 18.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).color(DIM()).size(crate::theme::ts(11.5)));
        });
}

/// The context gauge: a row of little bars that fill up, plus a number.
/// Green when there's room, amber when it's getting tight, coral when it's nearly out.
pub fn context_gauge(ui: &mut Ui, used: u32, window: u32, width: f32) {
    let share = (used as f32 / window.max(1) as f32).clamp(0.0, 1.0);
    let colour = if share > 0.85 {
        CORAL()
    } else if share > 0.62 {
        AMBER()
    } else {
        LAUREL()
    };
    let bars = 16usize;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 9.0), egui::Sense::hover());
    let gap = 2.0;
    let bw = (rect.width() - gap * (bars as f32 - 1.0)) / bars as f32;
    let filled = (share * bars as f32).ceil() as usize;
    for i in 0..bars {
        let x = rect.left() + i as f32 * (bw + gap);
        let r = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(bw, rect.height()));
        let on = i < filled;
        let c = if on {
            colour
        } else {
            crate::theme::wash(16)
        };
        ui.painter().rect_filled(r, egui::Rounding::same(2.0), c);
    }
    ui.label(
        RichText::new(format!("{} / {}", fmt_k(used), fmt_k(window)))
            .color(colour)
            .size(crate::theme::ts(10.5)),
    );
}

/// One message bubble. `tint` is the agent's colour; `face` draws the
/// sender's bird beside the bubble. The bubble is as wide as its text needs,
/// and your own messages sit on the right. Agents' markdown (bold, lists,
/// headings) is laid out, not shown as raw marks.
pub fn bubble(ui: &mut Ui, speaker: Speaker, who: &str, time: &str, body: &str, tint: Color32, face: Option<(u64, usize)>) {
    // The house: your own words sit on the right in a soft green bubble;
    // an agent's come under its bird and name, on the page itself.
    let to_right = speaker == Speaker::Me;
    let face_w = if speaker != Speaker::System && !to_right { ts(14.0) * 2.6 } else { 0.0 };
    let max_w = ((ui.available_width() - face_w) * 0.78).max(220.0);
    let _ = egui::vec2(14.0, 9.0);
    let name_col = match speaker {
        Speaker::Me => legible(AMBER()),
        Speaker::System => FOG(),
        _ => legible(tint),
    };
    // width: the longest line the text needs, capped
    let plain = md_plain(body);
    let natural = ui.painter().layout_no_wrap(plain.clone(), text_font(13.5), CREAM()).size().x;
    let head = if time.is_empty() { who.to_string() } else { format!("{who}  {time}") };
    let head_w = ui.painter().layout_no_wrap(head.clone(), egui::FontId::new(ts(12.5), strong_family()), CREAM()).size().x;
    let _ = (natural, head_w);

    let (bg, line) = if to_right { (crate::theme::BG_CARD_HI(), Color32::TRANSPARENT) } else { (Color32::TRANSPARENT, Color32::TRANSPARENT) };
    let pad = if to_right { egui::vec2(16.0, 11.0) } else { egui::vec2(2.0, 2.0) };
    let head_w = if to_right { 0.0 } else { head_w };
    let inner_w = (natural.max(head_w) + 4.0).min(max_w).max(40.0);
    let layout = if to_right { Layout::right_to_left(Align::Min) } else { Layout::left_to_right(Align::Min) };
    let whole = ui.with_layout(layout, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if face_w > 0.0 {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(face_w), egui::Sense::hover());
            match face {
                Some((seed, pal)) => crate::home::face(ui, r, seed, pal, false),
                None => you_mark(ui.painter(), r, who),
            }
        }
        egui::Frame::none()
            .fill(bg)
            .stroke(Stroke::new(0.8_f32, line))
            .rounding(egui::Rounding::same(14.0))
            .inner_margin(egui::Margin::symmetric(pad.x, pad.y))
            .show(ui, |ui| {
                ui.set_width(inner_w);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    if !to_right { ui.horizontal(|ui| {
                        if speaker == Speaker::System {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(9.0), egui::Sense::hover());
                            draw(ui.painter(), r, Icon::Dot, DIM(), 0.8);
                        }
                        ui.label(RichText::new(who).color(if speaker == Speaker::System { FOG() } else { CREAM() }).size(ts(14.0)).family(strong_family()));
                        let _ = name_col;
                        if !time.is_empty() {
                            ui.label(RichText::new(time).color(DIM()).size(ts(11.0)));
                        }
                    }); }
                    markdown(ui, body, 14.0, if speaker == Speaker::System { FOG() } else { CREAM() });
                });
            });
    });
    // Copy and Quote in reply, at the message's top right while it's pointed at
    let salt = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (who, body).hash(&mut h);
        h.finish()
    };
    let row = egui::Rect::from_min_max(whole.response.rect.min, egui::pos2(ui.max_rect().right(), whole.response.rect.bottom()));
    if speaker != Speaker::System {
        match hover_marks(ui, row, ("bubble", salt), &[(Icon::Copy, "Copy message"), (Icon::Quote, "Quote in reply")]) {
            Some(0) => {
                // Option-click copies the markdown as it was written
                let raw = ui.input(|i| i.modifiers.alt);
                copy_noted(ui.ctx(), if raw { body.to_string() } else { md_plain(body) }, row.right_top());
            }
            Some(1) => QUOTE.with(|q| *q.borrow_mut() = Some(quoted(body))),
            _ => {}
        }
    }
}


/// The frame of anything that needs the person: the ember wash, no outline.
/// It is the only place the orange shows as a surface.
pub fn needs_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(crate::theme::EMBER_WASH())
        .rounding(R_CARD)
        .inner_margin(egui::Margin::symmetric(16.0, 12.0))
}

/// The heading of a needs-you card: a bell and the words in ember.
pub fn needs_title(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (r, _) = ui.allocate_exact_size(Vec2::splat(15.0), egui::Sense::hover());
        draw(ui.painter(), r, Icon::Bell, crate::theme::EMBER(), 1.0);
        ui.label(RichText::new(text).color(crate::theme::EMBER()).size(crate::theme::ts(14.0)).family(crate::theme::strong_family()));
    });
}

/// The one filled orange button: the answer a needs-you card asks for.
pub fn ember_action(ui: &mut Ui, icon: Icon, label: &str) -> egui::Response {
    crate::icons::glyph_button(ui, icon, label, crate::theme::on_ember(), crate::theme::EMBER(), true)
}

/// Your own mark beside your messages: an ink disc with your initial.
pub fn you_mark(p: &egui::Painter, r: Rect, who: &str) {
    let c = r.center();
    let d = r.width().min(r.height()) * 0.86;
    p.circle_filled(c, d / 2.0, CREAM());
    let first = who.chars().next().unwrap_or('Y').to_uppercase().to_string();
    p.text(c, egui::Align2::CENTER_CENTER, first, egui::FontId::new((d * 0.5).max(14.0), strong_family()), BG_PANEL());
}

/// A flat text row with a label on the left and a value on the right.
pub fn kv_row(ui: &mut Ui, key: &str, value: &str, tint: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).color(DIM()).size(crate::theme::ts(11.5)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).color(tint).size(crate::theme::ts(11.5)));
        });
    });
}

/// A toggle drawn as a little pill switch, which suits the rounded style.
pub fn switch(ui: &mut Ui, on: &mut bool, tint: Color32, name: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(34.0, 18.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let _ = tint;
    let bg = if *on { crate::theme::accent_bright() } else { BG_LINE() };
    ui.painter().rect_filled(rect, egui::Rounding::same(9.0), bg);
    let knob_x = if *on {
        rect.right() - 9.0
    } else {
        rect.left() + 9.0
    };
    ui.painter().circle_filled(
        egui::pos2(knob_x, rect.center().y),
        6.5,
        if *on { crate::theme::on_accent() } else { FOG() },
    );
    let v = *on;
    let name = name.to_string();
    resp.widget_info(move || egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, v, &name));
    resp
}

/// A switch with a name VoiceOver reads out.
pub fn labelled_switch(ui: &mut Ui, on: &mut bool, tint: Color32, label: &str) -> egui::Response {
    let resp = switch(ui, on, tint, label);
    let v = *on;
    let l = label.to_string();
    resp.widget_info(move || egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, v, &l));
    resp
}

/// Give a hand-drawn control a name VoiceOver reads, and a visible ring when
/// it has keyboard focus (Tab). `selected` is for tabs and choices.
/// Takes clicks (to block what's behind, or to close) but is never a Tab
/// stop: a dimmed backdrop, a sheet's background, a popup's frame.
pub const BLOCK: egui::Sense = egui::Sense { click: true, drag: false, focusable: false };

/// A text box with the name VoiceOver reads (a hint isn't one), and the
/// focus ring when the keyboard is in it, as every other control has.
pub fn add_named_text(ui: &mut Ui, edit: impl egui::Widget, name: &str) -> egui::Response {
    let resp = ui.add(edit);
    name_text(ui, &resp, name);
    resp
}

/// Name a control by its id, for one egui makes itself (a pane's resize
/// edge, a dialog window).
pub fn name_id(ctx: &egui::Context, id: egui::Id, name: &str) {
    let n = name.to_string();
    ctx.accesskit_node_builder(id, |b| b.set_name(n));
}

/// Call first inside a scroll area: when Tab has just moved the focus to a
/// control this area clips, scroll it into view (egui leaves it hidden).
/// The message box's field: one quiet surface that grows with its text from
/// one line to `max_lines`, then scrolls inside itself. `add` gets the text
/// width and adds the text edit. The field draws its own focus ring, inside
/// its own rect, so the ring can't run over the buttons beside it.
pub fn grow_field<R>(ui: &mut Ui, edit_id: egui::Id, width: f32, line_h: f32, max_lines: f32, add: impl FnOnce(&mut Ui, f32) -> R) -> (R, egui::Rect) {
    // the text edit keeps its own 4pt margin inside this; the ring then hugs
    // it within 6pt on every side (the a11y test's bound)
    let pad = egui::vec2(6.0, 6.0);
    let bar = 0.0; // the thin scroll bar floats over the text edit's own margin
    let w = (width - pad.x * 2.0).max(40.0);
    ui.ctx().data_mut(|d| d.insert_temp(own_ring_key(edit_id), true));
    let mut got: Option<R> = None;
    let shown = egui::Frame::none()
        .fill(crate::theme::BG_DEEP())
        .rounding(egui::Rounding::same(crate::theme::R_CARD))
        .inner_margin(egui::Margin::symmetric(pad.x, pad.y))
        .show(ui, |ui| {
            ui.set_width(w);
            // the field asks for its text's height (up to the cap) even
            // where the space below is short, so the list above makes room
            let max_h = line_h * max_lines + 6.0;
            let seen_key = edit_id.with("grow_h");
            let seen = ui.ctx().data(|d| d.get_temp::<f32>(seen_key)).unwrap_or(0.0);
            let out = egui::ScrollArea::vertical()
                .id_salt(edit_id.with("grow"))
                .max_height(max_h)
                .min_scrolled_height(seen.min(max_h))
                .auto_shrink([false, true])
                .show(ui, |ui| add(ui, w - bar));
            let h = out.content_size.y;
            if (h - seen).abs() > 0.5 {
                ui.ctx().data_mut(|d| d.insert_temp(seen_key, h));
                ui.ctx().request_discard("the message box's text changed height");
            }
            got = Some(out.inner);
        });
    let r = got.expect("the field was added");
    let rect = shown.response.rect;
    if ui.memory(|m| m.has_focus(edit_id)) {
        // inside the field's edge, never past it
        ui.painter().rect_stroke(rect.shrink(1.0), egui::Rounding::same(crate::theme::R_CARD - 1.0), egui::Stroke::new(2.0_f32, crate::theme::AMBER()));
    }
    (r, rect)
}

/// A soft top edge for a scrolled list: lines that scroll up under the
/// header fade out over a few points instead of showing cut glyph tops.
pub fn fade_top(ui: &Ui, rect: egui::Rect, ground: egui::Color32, scrolled: f32) {
    // at the top of the list nothing is cut, and the first name must stay crisp
    if scrolled < 1.0 {
        return;
    }
    // a solid edge, then a fade over about one line, so a line cut by the
    // scroll never shows its glyph tops under the header
    // (about a line of chat text: a line half under the header is covered,
    // the line below it shows through the fade)
    let solid = 8.0;
    let h = crate::theme::ts(15.0) * 1.2;
    // the list's clip reaches a few points above its own top: cover those too
    let over = 6.0;
    {
        let band = egui::Rect::from_min_max(rect.min - egui::vec2(0.0, over), egui::pos2(rect.max.x, rect.min.y + solid));
        let mut m = egui::Mesh::default();
        m.add_colored_rect(band, ground);
        ui.painter().add(egui::Shape::mesh(m));
    }
    crate::work::spot_pub("list-fade".into(), egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), solid + h)));
    let top = egui::Rect::from_min_size(rect.min + egui::vec2(0.0, solid), egui::vec2(rect.width(), h));
    let mut mesh = egui::Mesh::default();
    let clear = egui::Color32::from_rgba_unmultiplied(ground.r(), ground.g(), ground.b(), 0);
    mesh.colored_vertex(top.left_top(), ground);
    mesh.colored_vertex(top.right_top(), ground);
    mesh.colored_vertex(top.left_bottom(), clear);
    mesh.colored_vertex(top.right_bottom(), clear);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// A focused widget whose ring its own code draws (see `grow_field`).
pub fn own_ring_key(id: egui::Id) -> egui::Id {
    egui::Id::new(("rookery_own_ring", id))
}

/// The height of one line of the message box's text.
pub fn field_line(ui: &Ui, size: f32) -> f32 {
    ui.fonts(|f| f.row_height(&crate::theme::text_font(size)))
}

pub fn follow_focus(ui: &mut Ui) {
    let key = egui::Id::new("rookery_follow_focus");
    let Some((layer, rect)) = ui.ctx().data(|d| d.get_temp::<(egui::LayerId, egui::Rect)>(key)) else { return };
    let clip = ui.clip_rect();
    if layer != ui.layer_id() || !ui.max_rect().union(clip).expand(2000.0).contains_rect(rect) {
        return;
    }
    let along_x = rect.center().x >= clip.left() && rect.center().x <= clip.right();
    let along_y = rect.center().y >= clip.top() - 4000.0 && rect.center().y <= clip.bottom() + 4000.0;
    if along_x && along_y && !clip.contains_rect(rect) {
        ui.scroll_to_rect(rect, None);
        ui.ctx().data_mut(|d| d.remove::<(egui::LayerId, egui::Rect)>(key));
    }
}

/// A long list that draws only the rows in sight. Each row is drawn once
/// to learn its height; after that, a row well outside the visible part is
/// just that much empty space. A row is measured again when its width, the
/// text size or its content (`size`) changes, so a streaming answer grows.
pub struct LazyRows {
    id: egui::Id,
    key: (u32, u32),
    heights: std::collections::HashMap<u64, (usize, f32)>,
}

impl LazyRows {
    pub fn begin(ui: &Ui, salt: impl std::hash::Hash) -> Self {
        let id = egui::Id::new(("lazy_rows", salt));
        let key = (ui.available_width().round() as u32, (crate::theme::ts(100.0) * 10.0) as u32);
        let (old_key, heights) = ui.ctx().data_mut(|d| d.remove_temp::<((u32, u32), std::collections::HashMap<u64, (usize, f32)>)>(id)).unwrap_or_default();
        let heights = if old_key == key { heights } else { Default::default() };
        LazyRows { id, key, heights }
    }

    /// `keep`: draw it even out of sight (a row being jumped to).
    pub fn row(&mut self, ui: &mut Ui, row: u64, size: usize, keep: bool, draw: impl FnOnce(&mut Ui)) {
        let top = ui.cursor().top();
        let clip = ui.clip_rect();
        let margin = clip.height().max(400.0);
        if let Some((s, h)) = self.heights.get(&row).copied() {
            if s == size && !keep && (top > clip.bottom() + margin || top + h < clip.top() - margin) {
                ui.add_space(h);
                return;
            }
        }
        draw(ui);
        let h = ui.cursor().top() - top;
        self.heights.insert(row, (size, h));
    }

    pub fn end(self, ui: &Ui) {
        ui.ctx().data_mut(|d| d.insert_temp(self.id, (self.key, self.heights)));
    }
}

/// Name a text box that was already added, and ring it while it has focus.
pub fn name_text(ui: &Ui, resp: &egui::Response, name: &str) {
    let n = name.to_string();
    ui.ctx().accesskit_node_builder(resp.id, |b| b.set_name(n));
}

/// Name a control that has none of its own (a combo box, a switch, a
/// card), and ring it while it has focus.
pub fn name_only(ui: &Ui, resp: &egui::Response, name: &str) {
    let n = name.to_string();
    ui.ctx().accesskit_node_builder(resp.id, |b| b.set_name(n));
}

pub fn named(_ui: &Ui, resp: &egui::Response, kind: egui::WidgetType, label: &str, selected: Option<bool>) {
    let l = label.to_string();
    resp.widget_info(move || match selected {
        Some(on) => egui::WidgetInfo::selected(kind, true, on, &l),
        None => egui::WidgetInfo::labeled(kind, true, &l),
    });
}

// ------------------------------------------------------------------ light markdown

/// The inline pieces of one line: plain, **bold** and `code`.
pub fn md_spans(line: &str) -> Vec<(String, u8)> {
    // 0 plain, 1 bold, 2 code, 3 emphasis. Emphasis follows CommonMark's
    // flanking rules (a `*` next to a quote still opens or closes), so marks
    // never show as literal asterisks; a lone `*` (2*3) stays as it is.
    enum Tok {
        Text(String),
        Code(String),
        Delim { ch: char, n: usize, open: bool, close: bool },
    }
    let punct = |c: char| !c.is_alphanumeric() && !c.is_whitespace();
    let chars: Vec<char> = line.chars().collect();
    let mut toks: Vec<Tok> = Vec::new();
    let mut i = 0;
    let mut text = String::new();
    while i < chars.len() {
        let c = chars[i];
        if c == '`' {
            if let Some(j) = chars[i + 1..].iter().position(|&x| x == '`') {
                if !text.is_empty() {
                    toks.push(Tok::Text(std::mem::take(&mut text)));
                }
                toks.push(Tok::Code(chars[i + 1..i + 1 + j].iter().collect()));
                i += j + 2;
                continue;
            }
        }
        if c == '*' || c == '_' {
            let mut n = 1;
            while i + n < chars.len() && chars[i + n] == c {
                n += 1;
            }
            let before = if i == 0 { ' ' } else { chars[i - 1] };
            let after = chars.get(i + n).copied().unwrap_or(' ');
            let left = !after.is_whitespace() && (!punct(after) || before.is_whitespace() || punct(before));
            let right = !before.is_whitespace() && (!punct(before) || after.is_whitespace() || punct(after));
            let (open, close) = if c == '_' {
                (left && (!right || punct(before)), right && (!left || punct(after)))
            } else {
                (left, right)
            };
            if !text.is_empty() {
                toks.push(Tok::Text(std::mem::take(&mut text)));
            }
            toks.push(Tok::Delim { ch: c, n, open, close });
            i += n;
            continue;
        }
        text.push(c);
        i += 1;
    }
    if !text.is_empty() {
        toks.push(Tok::Text(text));
    }
    // match closers to the nearest opener of the same mark
    let len = toks.len();
    let mut left_n: Vec<usize> = toks.iter().map(|t| if let Tok::Delim { n, .. } = t { *n } else { 0 }).collect();
    let mut opens: Vec<Vec<u8>> = vec![Vec::new(); len]; // styles that start after token
    let mut closes: Vec<Vec<u8>> = vec![Vec::new(); len]; // styles that end before token
    for ci in 0..len {
        let (ch, can_close) = match &toks[ci] {
            Tok::Delim { ch, close, .. } => (*ch, *close),
            _ => continue,
        };
        if !can_close {
            continue;
        }
        let mut oi = ci;
        while left_n[ci] > 0 && oi > 0 {
            oi -= 1;
            if let Tok::Delim { ch: oc, open, .. } = &toks[oi] {
                if *oc == ch && *open && left_n[oi] > 0 {
                    let k = if left_n[oi] >= 2 && left_n[ci] >= 2 { 2 } else { 1 };
                    let style = if k == 2 { 1u8 } else { 3u8 };
                    left_n[oi] -= k;
                    left_n[ci] -= k;
                    opens[oi].push(style);
                    closes[ci].insert(0, style);
                    oi = ci; // look again from the closer for what's left
                }
            }
        }
    }
    let mut out: Vec<(String, u8)> = Vec::new();
    let mut stack: Vec<u8> = Vec::new();
    let push = |out: &mut Vec<(String, u8)>, t: String, kind: u8| {
        if t.is_empty() {
            return;
        }
        match out.last_mut() {
            Some((s, k)) if *k == kind => s.push_str(&t),
            _ => out.push((t, kind)),
        }
    };
    let cur = |stack: &Vec<u8>| if stack.contains(&1) { 1 } else if stack.contains(&3) { 3 } else { 0 };
    for (ti, t) in toks.into_iter().enumerate() {
        match t {
            Tok::Text(x) => push(&mut out, x, cur(&stack)),
            Tok::Code(x) => push(&mut out, x, 2),
            Tok::Delim { ch, .. } => {
                for st in &closes[ti] {
                    if let Some(p) = stack.iter().rposition(|x| x == st) {
                        stack.remove(p);
                    }
                }
                let literal: String = std::iter::repeat(ch).take(left_n[ti]).collect();
                push(&mut out, literal, cur(&stack));
                for st in &opens[ti] {
                    stack.push(*st);
                }
            }
        }
    }
    out
}

/// Where a markdown link's words start and end in a line, once
/// `[words](address)` is swapped for these marks around the words.
pub const LINK_OPEN: char = '\u{E000}';
pub const LINK_CLOSE: char = '\u{E001}';

/// A line with each `[words](address)` turned into the words between two
/// marks, and the addresses in order. An address may hold brackets of its
/// own, and one still arriving (no closing bracket yet) counts too.
pub fn md_links(line: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(line.len());
    let mut urls = Vec::new();
    let b = line.as_bytes();
    let mut i = 0;
    while i < line.len() {
        if b[i] == b'[' {
            if let Some(close) = line[i + 1..].find("](").map(|k| i + 1 + k) {
                let words = &line[i + 1..close];
                let start = close + 2;
                // the address runs to the bracket that closes it
                let mut depth = 0i32;
                let mut end = None;
                for (k, c) in line[start..].char_indices() {
                    match c {
                        '(' => depth += 1,
                        ')' if depth == 0 => {
                            end = Some(start + k);
                            break;
                        }
                        ')' => depth -= 1,
                        c if c.is_whitespace() => break,
                        _ => {}
                    }
                }
                let url_end = end.unwrap_or_else(|| line[start..].find(char::is_whitespace).map_or(line.len(), |k| start + k));
                let url = &line[start..url_end];
                let still_coming = end.is_none() && url_end == line.len();
                let ok = !words.is_empty() && !words.contains('[') && (end.is_some() || still_coming) && !url.is_empty();
                if ok {
                    out.push(LINK_OPEN);
                    out.push_str(words);
                    out.push(LINK_CLOSE);
                    urls.push(url.to_string());
                    i = end.map_or(url_end, |e| e + 1);
                    continue;
                }
            }
        }
        let c = line[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    (out, urls)
}

/// Web addresses in a piece of text, as byte ranges (trailing punctuation
/// such as a closing bracket or full stop is left out).
pub fn find_urls(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(k) = text[from..].find("http") {
        let s = from + k;
        let rest = &text[s..];
        if !(rest.starts_with("https://") || rest.starts_with("http://")) || (s > 0 && text[..s].chars().last().is_some_and(|c| c.is_alphanumeric())) {
            from = s + 4;
            continue;
        }
        let mut e = s + rest.find(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '"' || c == '\u{201d}').unwrap_or(rest.len());
        while e > s && text[..e].ends_with(|c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '\'' | '*')) {
            e -= text[..e].chars().last().unwrap().len_utf8();
        }
        if e > s + 8 {
            out.push((s, e));
        }
        from = e.max(s + 4);
    }
    out
}

/// The text with markdown marks taken out, for short previews.
pub fn md_plain(text: &str) -> String {
    text.lines()
        .map(|l| {
            let t = l.trim_start();
            let t = t.trim_start_matches('#').trim_start();
            let (t, _) = md_links(t);
            md_spans(&t).into_iter().map(|(s, _)| s.replace([LINK_OPEN, LINK_CLOSE], "")).collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Shows text the way agents write it: headings, bullet and numbered lists,
/// **bold**, *emphasis* (drawn in the serif, never slanted) and `code`.
/// The words can be selected and copied (drag, then Cmd+C), and web
/// addresses open in the browser. Returns what was shown, for a menu.
pub fn markdown(ui: &mut Ui, text: &str, size: f32, color: Color32) -> Option<egui::Response> {
    let width = ui.available_width();
    ui.spacing_mut().item_spacing.y = 4.0;
    let mut all: Option<egui::Response> = None;
    for raw in text.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            ui.add_space(size * 0.45);
            continue;
        }
        let (body, heading, bullet) = if let Some(h) = trimmed.strip_prefix("### ").or_else(|| trimmed.strip_prefix("## ")).or_else(|| trimmed.strip_prefix("# ")) {
            (h, true, None)
        } else if let Some(b) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")).or_else(|| trimmed.strip_prefix("\u{2022} ")) {
            (b, false, Some("\u{2022}".to_string()))
        } else if let Some(dot) = trimmed.find(". ").filter(|&i| i > 0 && i <= 3 && trimmed[..i].chars().all(|c| c.is_ascii_digit())) {
            (&trimmed[dot + 2..], false, Some(format!("{}.", &trimmed[..dot])))
        } else {
            (trimmed, false, None)
        };
        let indent = if bullet.is_some() { size * 1.4 } else { 0.0 };
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = width - indent;
        // links, as char ranges of the job's text
        let mut links: Vec<(usize, usize, String)> = Vec::new();
        let mut at = 0usize;
        // [words](address) shows only the words, as a link
        let (body, urls) = md_links(body);
        let mut in_link: Option<(usize, usize)> = None; // which link, and where its words began
        let mut next_link = 0usize;
        for (s, kind) in md_spans(&body) {
            let font = if heading || kind == 1 || kind == 3 {
                egui::FontId::new(ts(if heading { size + 2.0 } else { size }), strong_family())
            } else if kind == 2 {
                mono(size - 1.0)
            } else {
                text_font(size)
            };
            let base = egui::TextFormat {
                font_id: font,
                color,
                background: if kind == 2 { BG_CARD_HI() } else { Color32::TRANSPARENT },
                line_height: Some(ts(size) * 1.4),
                ..Default::default()
            };
            let link_col = accent_bright();
            let linked = egui::TextFormat { color: link_col, underline: Stroke::new(1.0_f32, link_col), ..base.clone() };
            if s.contains([LINK_OPEN, LINK_CLOSE]) || in_link.is_some() {
                // a span with a link's words in it, or inside one
                let mut run = String::new();
                let flush = |job: &mut egui::text::LayoutJob, run: &mut String, linkf: bool| {
                    if !run.is_empty() {
                        job.append(run, 0.0, if linkf { linked.clone() } else { base.clone() });
                        run.clear();
                    }
                };
                for c in s.chars() {
                    if c == LINK_OPEN {
                        flush(&mut job, &mut run, in_link.is_some());
                        in_link = Some((next_link, at));
                        next_link += 1;
                    } else if c == LINK_CLOSE {
                        flush(&mut job, &mut run, true);
                        if let Some((k, from)) = in_link.take() {
                            if let Some(u) = urls.get(k) {
                                links.push((from, at, u.clone()));
                            }
                        }
                    } else {
                        run.push(c);
                        at += 1;
                    }
                }
                flush(&mut job, &mut run, in_link.is_some());
                continue;
            }
            let mut pos = 0;
            for (a, b) in if kind == 2 { Vec::new() } else { find_urls(&s) } {
                job.append(&s[pos..a], 0.0, base.clone());
                at += s[pos..a].chars().count();
                let url = s[a..b].to_string();
                let n = url.chars().count();
                links.push((at, at + n, url.clone()));
                job.append(&url, 0.0, linked.clone());
                at += n;
                pos = b;
            }
            at += s[pos..].chars().count();
            job.append(&s[pos..], 0.0, base);
        }
        if heading {
            ui.add_space(size * 0.3);
        }
        let shown = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if let Some(b) = &bullet {
                let (r, _) = ui.allocate_exact_size(Vec2::new(indent, ts(size) * 1.4), egui::Sense::hover());
                ui.painter().text(egui::pos2(r.left() + 2.0, r.center().y), egui::Align2::LEFT_CENTER, b, text_font(size), FOG());
            }
            let galley = ui.fonts(|f| f.layout_job(job));
            // selectable, but not a Tab stop: Tab goes control to control
            let resp = ui.add(egui::Label::new(egui::WidgetText::Galley(galley.clone())).selectable(true).sense(egui::Sense::hover()));
            if !links.is_empty() {
                link_clicks(ui, &resp, &galley, &links);
            }
            resp
        });
        let r = shown.inner;
        all = Some(match all {
            Some(a) => a.union(r),
            None => r,
        });
    }
    all
}

/// A click on a web address in shown text opens it; right-click copies it.
fn link_clicks(ui: &Ui, resp: &egui::Response, galley: &std::sync::Arc<egui::Galley>, links: &[(usize, usize, String)]) {
    let at = |p: egui::Pos2| -> Option<String> {
        let c = galley.cursor_from_pos(p - resp.rect.min).ccursor.index;
        links.iter().find(|(a, b, _)| c >= *a && c < *b).map(|(_, _, u)| u.clone())
    };
    if let Some(p) = resp.hover_pos() {
        if at(p).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    let key = resp.id.with("link_menu");
    if resp.clicked() {
        if let Some(u) = resp.interact_pointer_pos().and_then(at) {
            ui.ctx().open_url(egui::OpenUrl::new_tab(u));
        }
    }
    if resp.secondary_clicked() {
        let u = resp.interact_pointer_pos().and_then(at);
        ui.ctx().data_mut(|d| d.insert_temp(key, u));
    }
    if let Some(Some(u)) = ui.ctx().data(|d| d.get_temp::<Option<String>>(key)) {
        let near = resp.rect.right_top();
        words_menu(ui, resp, key, |ui| {
            if ui.button("Copy link").clicked() {
                copy_noted(ui.ctx(), u.clone(), near);
            }
            if ui.button("Open link").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(u.clone()));
            }
        });
    }
}

/// A right-click menu for words that can be selected. egui's own
/// `context_menu` turns the words into a Tab stop (it asks for clicks with
/// focus), which trapped Tab on a message; this one opens from the words'
/// right-click and leaves the focus order alone. Any click closes it.
pub fn words_menu(ui: &Ui, resp: &egui::Response, id: egui::Id, add: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let key = id.with("words_menu");
    if resp.secondary_clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            ctx.data_mut(|d| d.insert_temp(key, p));
            return;
        }
    }
    let Some(p) = ctx.data(|d| d.get_temp::<egui::Pos2>(key)) else { return };
    let shown = egui::Area::new(key).order(egui::Order::Foreground).fixed_pos(p).constrain(true).show(&ctx, |ui| {
        egui::Frame::menu(ui.style()).show(ui, |ui| {
            ui.set_min_width(160.0);
            ui.with_layout(Layout::top_down_justified(Align::Min), add);
        });
    });
    let clicked = ctx.input(|i| i.pointer.any_click() || i.key_pressed(egui::Key::Escape));
    if clicked {
        let _ = shown;
        ctx.data_mut(|d| d.remove::<egui::Pos2>(key));
    }
}

/// Copies text and says "Copied" for a moment beside where it was asked.
pub fn copy_noted(ctx: &egui::Context, text: String, near: egui::Pos2) {
    ctx.copy_text(text);
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("rookery_copied"), (near, now)));
}

/// The "Copied" word, drawn each frame while it lasts (call once a frame).
pub fn copied_note(ctx: &egui::Context) {
    let Some((at, t)) = ctx.data(|d| d.get_temp::<(egui::Pos2, f64)>(egui::Id::new("rookery_copied"))) else { return };
    let now = ctx.input(|i| i.time);
    if now - t > 1.4 {
        return;
    }
    ctx.request_repaint();
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("rookery_copied_layer")));
    let g = p.layout_no_wrap("Copied".into(), text_font(11.5), on_accent());
    let r = egui::Rect::from_min_size(at + egui::vec2(-g.size().x - 14.0, -g.size().y - 12.0), g.size() + egui::vec2(12.0, 6.0));
    p.rect_filled(r, egui::Rounding::same(R_INNER), accent_bright());
    p.galley(r.min + egui::vec2(6.0, 3.0), g, on_accent());
}

/// Small action marks at the top right of `rect`, shown while the pointer
/// is over it. Returns the index of the one clicked.
pub fn hover_marks(ui: &mut Ui, rect: egui::Rect, salt: impl std::hash::Hash + Copy, marks: &[(Icon, &str)]) -> Option<usize> {
    let s = 22.0;
    let shown = ui.rect_contains_pointer(rect.expand2(egui::vec2(0.0, 2.0)))
        || marks.iter().enumerate().any(|(k, _)| ui.memory(|m| m.has_focus(egui::Id::new(("hover_mark", salt, k)))));
    if !shown {
        return None;
    }
    let mut hit = None;
    for (k, (icon, name)) in marks.iter().enumerate() {
        let r = egui::Rect::from_min_size(egui::pos2(rect.right() - (k as f32 + 1.0) * (s + 4.0), rect.top()), egui::vec2(s, s));
        let resp = ui.interact(r, egui::Id::new(("hover_mark", salt, k)), egui::Sense::click());
        named(ui, &resp, egui::WidgetType::Button, name, None);
        crate::work::spot_pub(format!("mark:{name}"), r);
        let fill = if resp.hovered() { BG_CARD_HI() } else { BG_DEEP() };
        ui.painter().rect_filled(r, egui::Rounding::same(R_INNER), fill);
        draw(ui.painter(), r.shrink(4.0), *icon, if resp.hovered() { CREAM() } else { FOG() }, 0.9);
        let resp = resp.on_hover_text(*name);
        if resp.clicked() {
            hit = Some(k);
        }
    }
    hit
}

thread_local! {
    /// "Quote in reply" from a message: the open message box takes it.
    pub static QUOTE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The text as a quote: each line starts with "> ".
pub fn quoted(text: &str) -> String {
    let mut q: String = md_plain(text).lines().map(|l| format!("> {l}\n")).collect();
    q.push('\n');
    q
}

#[cfg(test)]
mod md_tests {
    use super::*;

    #[test]
    fn markdown_links_show_only_their_words() {
        let (t, u) = md_links("Bird Notes, [Feb 2026](https://example.com/blog/how-birds-find-their-way-home/): after");
        assert_eq!(t, "Bird Notes, \u{E000}Feb 2026\u{E001}: after");
        assert_eq!(u, vec!["https://example.com/blog/how-birds-find-their-way-home/".to_string()]);
        // two in a line, brackets inside the address, bold words
        let (t, u) = md_links("[a](https://x.org/a_(b)) and [**b**](https://y.org/)");
        assert_eq!(t, "\u{E000}a\u{E001} and \u{E000}**b**\u{E001}");
        assert_eq!(u, vec!["https://x.org/a_(b)".to_string(), "https://y.org/".to_string()]);
        // still arriving: the words show, the address so far is kept
        let (t, u) = md_links("see [Nov 2025 study](https://example.com/blog/how-to");
        assert_eq!(t, "see \u{E000}Nov 2025 study\u{E001}");
        assert_eq!(u.len(), 1);
        // not a link: left as written
        assert_eq!(md_links("a [note] (aside) and [x]").0, "a [note] (aside) and [x]");
        // previews drop the marks and the address
        assert_eq!(md_plain("- Their [Nov 2025](https://a.b/c) study, **[bold](https://a.b)**"), "- Their Nov 2025 study, bold");
        let spans = md_spans(&md_links("**[bold](https://a.b)** then").0);
        assert_eq!(spans[0].1, 1, "bold kept around a link");
    }

    #[test]
    fn emphasis_next_to_quotes_and_punctuation_loses_its_marks() {
        let plain = |t: &str| md_spans(t).into_iter().map(|(s, _)| s).collect::<String>();
        assert_eq!(plain("the *\"Audit-Ready Certified\"* badge"), "the \"Audit-Ready Certified\" badge");
        assert_eq!(md_spans("*\"x\"*"), vec![("\"x\"".into(), 3)]);
        assert_eq!(md_spans("**\"x\"**"), vec![("\"x\"".into(), 1)]);
        assert_eq!(md_spans("_x_"), vec![("x".into(), 3)]);
        assert_eq!(plain("2*3"), "2*3");
        assert_eq!(plain("snake_case_name"), "snake_case_name");
        assert_eq!(plain("a * b"), "a * b");
        assert_eq!(md_spans("***both***"), vec![("both".into(), 1)]);
    }

    #[test]
    fn web_addresses_are_found_without_trailing_punctuation() {
        let t = "see https://example.com/a?b=1. and (http://x.io/y) or https://z.dev";
        let got: Vec<&str> = find_urls(t).into_iter().map(|(a, b)| &t[a..b]).collect();
        assert_eq!(got, vec!["https://example.com/a?b=1", "http://x.io/y", "https://z.dev"]);
    }

    #[test]
    fn bold_and_code_are_found_and_marks_dropped() {
        assert_eq!(
            md_spans("a **b** `c` d"),
            vec![("a ".into(), 0), ("b".into(), 1), (" ".into(), 0), ("c".into(), 2), (" d".into(), 0)]
        );
        assert_eq!(md_plain("## Plan\n- **1. My filter** is `#27`"), "Plan\n- 1. My filter is #27");
    }
}

/// A message between agents, as one compact row: who asked whom, the first
/// line, and how many files. Click it to read the whole message and the files.
pub fn relay_row(ui: &mut Ui, salt: impl std::hash::Hash, m: &crate::model::Message) {
    let id = egui::Id::new(("relay", salt, m.id));
    let open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let first = m.text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let frame = egui::Frame::none()
        .inner_margin(egui::Margin::symmetric(2.0, 4.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                draw(ui.painter(), r, Icon::Send, IRIS(), 0.8);
                ui.label(RichText::new(&m.who).color(CREAM()).size(crate::theme::ts(11.5)).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(&m.time).color(DIM()).size(crate::theme::ts(10.5)));
                    if !m.attachments.is_empty() {
                        let n = m.attachments.len();
                        chip(ui, Some(Icon::Paperclip), &format!("{n} file{}", if n == 1 { "" } else { "s" }), FOG());
                    }
                    if !open {
                        // The first line fills what's left, cut short before the time.
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(first).color(DIM()).size(crate::theme::ts(11.0))).truncate());
                        });
                    }
                });
            });
            if open {
                ui.add_space(3.0);
                crate::widgets::markdown(ui, m.text.trim(), 14.0, CREAM());
                for f in &m.attachments {
                    ui.label(RichText::new(format!("\u{25b8} {}  \u{b7}  {}", f.name, f.size_label())).monospace().color(FOG()).size(crate::theme::ts(11.0)));
                }
            }
        });
    let hit = ui.interact(frame.response.rect, id.with("hit"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    named(ui, &hit, egui::WidgetType::Button, &format!("Message from {}: {}", m.who, md_plain(&m.text).chars().take(140).collect::<String>()), Some(open));
    if hit.clicked() {
        ui.data_mut(|d| d.insert_temp(id, !open));
    }
    ui.add_space(3.0);
}

/// Row actions that show on hover or keyboard focus. They stay in place and
/// focusable when hidden (only their ink fades), so Tab still reaches them
/// and the row doesn't jump. `row` is the whole row's rect.
pub fn hover_actions<R>(ui: &mut Ui, row: Rect, key: impl std::hash::Hash, add: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.id().with(("hover_actions", key));
    let focused_before = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let show = ui.rect_contains_pointer(row) || focused_before;
    let r = ui.scope(|ui| {
        if !show {
            ui.set_opacity(0.0);
        }
        add(ui)
    });
    let area = r.response.rect;
    let inside = ui.ctx().memory(|m| m.focused()).is_some_and(|f| ui.ctx().read_response(f).is_some_and(|x| area.contains_rect(x.rect)));
    if inside != focused_before {
        ui.ctx().data_mut(|d| d.insert_temp(id, inside));
        ui.ctx().request_repaint();
    }
    r.inner
}

thread_local! {
    /// Pictures and the layout test: draw what shows on hover as if the
    /// pointer were on it, so it is seen and checked.
    pub static FORCE_HOVER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn force_hover() -> bool {
    FORCE_HOVER.with(|f| f.get())
}
