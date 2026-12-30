// Rookery — colours and look.
//
// The look is The house (DESIGN.md): a menu column beside a cutaway house
// where each agent has its own room, day and evening colours that follow the
// clock, and one orange (EMBER) kept for the things that need the person.

use egui::{Color32, Stroke};

// Two palettes, one set of names. Every colour is a function so the whole app
// switches between light and dark at once (see `set_dark`).
use std::sync::atomic::{AtomicBool, Ordering};

static DARK: AtomicBool = AtomicBool::new(true);
/// Text size in percent (Settings > Appearance > Text size).
#[cfg(not(test))]
static TEXT_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);
// one per test thread, so a test at 140% can't change another test's sizes
#[cfg(test)]
thread_local! {
    static TEXT_SCALE: std::sync::atomic::AtomicU32 = const { std::sync::atomic::AtomicU32::new(100) };
}
#[cfg(not(test))]
fn text_scale_swap(p: u32) -> u32 { TEXT_SCALE.swap(p, Ordering::Relaxed) }
#[cfg(not(test))]
fn text_scale() -> u32 { TEXT_SCALE.load(Ordering::Relaxed) }
#[cfg(test)]
fn text_scale_swap(p: u32) -> u32 { TEXT_SCALE.with(|t| t.swap(p, Ordering::Relaxed)) }
#[cfg(test)]
fn text_scale() -> u32 { TEXT_SCALE.with(|t| t.load(Ordering::Relaxed)) }
/// A whole theme the person sets up themselves in Settings > Appearance.
/// Every colour in the app comes from these ten.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Palette {
    pub background: [u8; 3],
    pub panel: [u8; 3],
    pub card: [u8; 3],
    pub line: [u8; 3],
    pub text: [u8; 3],
    pub secondary: [u8; 3],
    pub accent: [u8; 3],
    pub highlight: [u8; 3],
    pub good: [u8; 3],
    pub warning: [u8; 3],
}

impl Default for Palette {
    fn default() -> Self {
        // the evening house's colours, for a file that never had its own
        Palette {
            background: [11, 43, 41], panel: [15, 51, 49], card: [29, 81, 76], line: [43, 96, 90],
            text: [253, 243, 220], secondary: [169, 205, 195], accent: [255, 207, 107], highlight: [140, 200, 255],
            good: [120, 220, 150], warning: [255, 166, 153],
        }
    }
}



fn c3(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Relative luminance (WCAG), 0 for black and 1 for white.
pub fn luminance(c: Color32) -> f64 {
    let f = |v: u8| {
        let s = v as f64 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// How well one colour reads on another: 1 (not at all) to 21.
pub fn contrast(a: Color32, b: Color32) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Mix two colours: 0 gives `a`, 1 gives `b`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// A colour (an agent's own, say) made readable as text on the usual
/// surfaces: cards, panels and the deep background, in the current mode.
pub fn legible(c: Color32) -> Color32 {
    let g = [BG_CARD(), BG_PANEL(), BG_DEEP(), BG_CARD_HI()].map(|x| [x.r(), x.g(), x.b()]);
    let [r, gg, b] = readable([c.r(), c.g(), c.b()], &g, 4.5);
    Color32::from_rgb(r, gg, b)
}

/// Move a text colour towards white or black (whichever its ground is not)
/// until it reads at `target`:1 on every ground.
pub fn readable(text: [u8; 3], grounds: &[[u8; 3]], target: f64) -> [u8; 3] {
    let worst = |c: Color32| grounds.iter().map(|g| contrast(c, c3(*g))).fold(f64::MAX, f64::min);
    let start = c3(text);
    if worst(start) >= target {
        return text;
    }
    let dark_ground = grounds.iter().map(|g| luminance(c3(*g))).sum::<f64>() / (grounds.len().max(1) as f64) < 0.4;
    let end = if dark_ground { Color32::WHITE } else { Color32::BLACK };
    for k in 1..=40 {
        let c = mix(start, end, k as f32 / 40.0);
        if worst(c) >= target {
            return [c.r(), c.g(), c.b()];
        }
    }
    [end.r(), end.g(), end.b()]
}

/// Text size, 85 to 140 percent.
pub fn set_text_scale(ctx: &egui::Context, percent: u32) {
    let p = percent.clamp(85, 140);
    if text_scale_swap(p) != p {
        apply(ctx);
    }
}

/// A text size, grown or shrunk by the person's text size setting.
///
/// Sizes in the code are design sizes. Before they reach the screen they
/// land on the house's steps (see `base_size`): secondary 15, body 16,
/// headings above. So nothing is drawn below 15 at the default setting,
/// and the order of sizes stays, so headings still stand out.
pub fn ts(size: f32) -> f32 {
    (base_size(size) * text_scale() as f32 / 100.0).round().max(6.0)
}

/// The size at 100% text size.
pub fn base_size(size: f32) -> f32 {
    // the house's type: secondary 15, body 16, headings keep their steps.
    // Every size the code asks for lands on one of these, in order.
    if size < 14.0 {
        // small asks (9 to 14) become secondary text, 15 to 15.5
        15.0 + (size - 9.0).clamp(0.0, 5.0) * 0.1
    } else if size < 16.0 {
        // ordinary text (14 to 16) is body, 16 to 17
        16.0 + (size - 14.0) * 0.5
    } else {
        // headings: 17.6 and up, so they stay above body
        size * 1.1
    }
}

/// The family for strong text (names, headings, buttons): Familjen
/// Grotesk SemiBold, with Inter SemiBold behind it.
pub fn strong_family() -> egui::FontFamily {
    egui::FontFamily::Name("strong".into())
}

/// Rookery's type: Inter (SIL Open Font License, assets/fonts), Regular for
/// reading and SemiBold for headings. egui's own fonts stay behind it as
/// fallbacks for symbols and emoji Inter doesn't have.
/// Up to four layout passes a frame: a piece measured as it's drawn (the
/// composer, a chip in a wrapping row) can ask for the frame to be laid out
/// again before it's shown, so nothing jumps or spills for a frame.
pub fn allow_relayout(ctx: &egui::Context) {
    ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::new(4).unwrap());
}

/// House type: SF Pro (the Mac's own text face) for reading and
/// Iowan Old Style Bold for names and headings, both read from the system
/// at start. Inter (bundled, SIL Open Font License) stands behind each, so
/// the app still has type on a Mac without them; egui's fonts follow for
/// symbols and emoji.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let add = |f: &mut egui::FontDefinitions, k: &str, b: &'static [u8]| {
        f.font_data.insert(k.into(), egui::FontData::from_static(b));
    };
    // Familjen Grotesk (SIL Open Font License, assets/fonts): the house's
    // type. Inter stays behind it for anything it lacks, then egui's own.
    add(&mut fonts, "familjen", include_bytes!("../assets/fonts/FamiljenGrotesk-Regular.ttf"));
    add(&mut fonts, "familjen-semibold", include_bytes!("../assets/fonts/FamiljenGrotesk-SemiBold.ttf"));
    add(&mut fonts, "familjen-bold", include_bytes!("../assets/fonts/FamiljenGrotesk-Bold.ttf"));
    add(&mut fonts, "inter", include_bytes!("../assets/fonts/Inter-Regular.ttf"));
    add(&mut fonts, "inter-semibold", include_bytes!("../assets/fonts/Inter-SemiBold.ttf"));
    let fallbacks = fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    let chain = |first: &str, second: &str| {
        let mut v = vec![first.to_string(), second.to_string()];
        v.extend(fallbacks.iter().cloned());
        v
    };
    fonts.families.insert(egui::FontFamily::Proportional, chain("familjen", "inter"));
    fonts.families.insert(strong_family(), chain("familjen-semibold", "inter-semibold"));
    fonts.families.insert(egui::FontFamily::Name("bold".into()), chain("familjen-bold", "inter-semibold"));
    ctx.set_fonts(fonts);
}

/// A see-through colour. egui's own `from_rgba_unmultiplied` premultiplies in
/// linear light, which makes faint washes several times stronger than asked
/// (a 5% tint showed as a solid purple band). This blends the way the
/// numbers read.
pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let m = |v: u8| ((v as u16 * a as u16 + 127) / 255) as u8;
    Color32::from_rgba_premultiplied(m(r), m(g), m(b), a)
}
/// The main button's fill: the bright accent in dark mode, the deep one in
/// light mode (white on it).
pub fn accent_bright() -> Color32 {
    AMBER()
}

/// Text on the accent fill: dark ink on a bright accent, white on a deep one.
pub fn on_accent() -> Color32 {
    let a = accent_bright();
    let ink = Color32::from_rgb(34, 24, 8);
    if contrast(ink, a) >= contrast(Color32::WHITE, a) { ink } else { Color32::WHITE }
}

/// For tests: light or dark, without restyling a window.
#[cfg(test)]
pub fn test_mode(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
}

/// The hour on this Mac's clock (0 to 23).
pub fn local_hour() -> u32 {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let off = chrono_offset_secs();
    (((secs + off).rem_euclid(86_400)) / 3_600) as u32
}

/// The Mac's offset from UTC in seconds, from `localtime_r`.
fn chrono_offset_secs() -> i64 {
    #[cfg(unix)]
    unsafe {
        let t: libc::time_t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if !libc::localtime_r(&t, &mut tm).is_null() {
            return tm.tm_gmtoff as i64;
        }
    }
    0
}

thread_local! {
    /// Drawing for paper on this thread: the Day palette, whatever the window shows.
    static FORCE_DAY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
thread_local! {
    static FORCE_TEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Tests: draw Day or Evening on this thread, whatever other tests do.
#[cfg(test)]
pub fn in_mode<T>(dark: bool, f: impl FnOnce() -> T) -> T {
    let was = FORCE_TEST.with(|d| d.replace(Some(dark)));
    let out = f();
    FORCE_TEST.with(|d| d.set(was));
    out
}

/// Draw in the Day palette on this thread while `f` runs (pictures and PDFs).
pub fn in_day<T>(f: impl FnOnce() -> T) -> T {
    let was = FORCE_DAY.with(|d| d.replace(true));
    let out = f();
    FORCE_DAY.with(|d| d.set(was));
    out
}

/// Evening, as a word for people: "evening" or "day".
pub fn is_dark() -> bool {
    if FORCE_DAY.with(|d| d.get()) {
        return false;
    }
    #[cfg(test)]
    if let Some(d) = FORCE_TEST.with(|d| d.get()) {
        return d;
    }
    DARK.load(Ordering::Relaxed)
}

fn pick(dark: (u8, u8, u8), light: (u8, u8, u8)) -> Color32 {
    let (r, g, b) = if is_dark() { dark } else { light };
    Color32::from_rgb(r, g, b)
}

/// Light, Dark, or whatever the Mac is set to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize, Default)]
pub enum Appearance {
    #[default]
    System,
    /// Day (was Light).
    Light,
    /// Evening (was Dark).
    Dark,
    /// Retired: was your own colours. Read as Match the Mac.
    Custom,
    /// Day from 07:00, evening from 18:00.
    Clock,
}

impl Appearance {
    pub const ALL: [Appearance; 4] = [Appearance::System, Appearance::Clock, Appearance::Light, Appearance::Dark];
    pub fn label(self) -> &'static str {
        match self {
            Appearance::System | Appearance::Custom => "Match the Mac",
            Appearance::Light => "Day",
            Appearance::Dark => "Evening",
            Appearance::Clock => "By the clock",
        }
    }
    /// Whether this choice means dark right now. `system_dark` is the Mac's
    /// own setting when known; Rookery falls back to dark when it isn't.
    pub fn wants_dark(self, system_dark: Option<bool>) -> bool {
        match self {
            Appearance::Dark => true,
            Appearance::Light => false,
            Appearance::System | Appearance::Custom => system_dark.unwrap_or(false),
            Appearance::Clock => {
                // the panels keep to the two tested palettes, switching once
                // each way; the scene behind follows the sky in between
                let h = (crate::daylight::minutes_now() / 60.0) as u32;
                !(7..18).contains(&h)
            }
        }
    }
}

#[allow(non_snake_case)]
pub fn BG_DEEP() -> Color32 { pick((11, 43, 41), (244, 248, 245)) } // the ground behind panels
#[allow(non_snake_case)]
pub fn BG_PANEL() -> Color32 { pick((15, 51, 49), (255, 255, 255)) } // the panel the text sits on
#[allow(non_snake_case)]
pub fn BG_CARD() -> Color32 { pick((15, 51, 49), (255, 255, 255)) } // the same as the panel: no boxes in boxes
#[allow(non_snake_case)]
pub fn BG_CARD_HI() -> Color32 { pick((29, 81, 76), (234, 242, 236)) } // soft fill: inputs, quiet buttons, hover
#[allow(non_snake_case)]
pub fn BG_LINE() -> Color32 { pick((43, 96, 90), (213, 227, 218)) } // hairlines


/// The one orange: only on what needs the person (an approval, a hold, a
/// question waiting). Never decoration, never a plain button.
#[allow(non_snake_case)]
pub fn EMBER() -> Color32 {
    pick((255, 166, 110), (166, 60, 8))
}
/// The wash behind something that needs the person.
#[allow(non_snake_case)]
pub fn EMBER_WASH() -> Color32 { pick((61, 58, 44), (253, 227, 210)) }
/// The needs-you card's own fill and the ink on it (the mockup's `.ask`).
pub fn ask_fill() -> Color32 { Color32::from_rgb(242, 106, 27) }
pub fn ask_ink() -> Color32 { Color32::from_rgb(42, 15, 0) }
/// Text on an EMBER fill.
pub fn on_ember() -> Color32 { if is_dark() { Color32::from_rgb(42, 15, 0) } else { Color32::WHITE } }

#[allow(non_snake_case)]
pub fn CREAM() -> Color32 { pick((253, 243, 220), (20, 48, 46)) } // main text
#[allow(non_snake_case)]
pub fn FOG() -> Color32 { pick((169, 205, 195), (81, 100, 95)) } // secondary text
#[allow(non_snake_case)]
pub fn DIM() -> Color32 { FOG() } // faint text: the same as Fog, one secondary colour

#[allow(non_snake_case)]
pub fn AMBER() -> Color32 { pick((255, 207, 107), (184, 50, 40)) } // the one go colour: main buttons, the current page
#[allow(non_snake_case)]
pub fn CORAL() -> Color32 { pick((255, 166, 153), (179, 38, 30)) } // error / stop
#[allow(non_snake_case)]
pub fn LAUREL() -> Color32 { pick((143, 224, 174), (24, 106, 64)) } // running / ok
/// Rooms and the browser once had their own colour; in the house they use
/// the accent, so a screen has one interactive colour.
#[allow(non_snake_case)]
pub fn IRIS() -> Color32 { AMBER() }
/// Claude's own colour: a calm clay, so its spend never reads as a warning.
#[allow(non_snake_case)]
pub fn CLAY() -> Color32 { pick((224, 180, 140), (138, 90, 60)) }
#[allow(non_snake_case)]
pub fn BLUE() -> Color32 { pick((159, 208, 240), (31, 106, 168)) } // info, and Codex

/// A soft wash for hovers and empty bars: light on dark, dark on light.
pub fn wash(alpha: u8) -> Color32 {
    if is_dark() {
        rgba(255, 255, 255, alpha)
    } else {
        rgba(0, 0, 0, alpha)
    }
}

/// A colour at a given opacity, for washes and outlines.
pub fn tinted(c: Color32, alpha: u8) -> Color32 {
    rgba(c.r(), c.g(), c.b(), alpha)
}

/// Fixed light tints (provider colours) darkened in light mode so they stay readable.
pub fn ink(c: Color32) -> Color32 {
    if is_dark() {
        c
    } else {
        let k = 0.55;
        Color32::from_rgb((c.r() as f32 * k) as u8, (c.g() as f32 * k) as u8, (c.b() as f32 * k) as u8)
    }
}

/// Switch palettes and restyle. Cheap to call; does nothing if unchanged.
pub fn set_dark(ctx: &egui::Context, dark: bool) {
    if DARK.swap(dark, Ordering::Relaxed) != dark {
        apply(ctx);
    }
}

pub const R_CARD: f32 = 8.0;
pub const R_INNER: f32 = 6.0;
/// Chips are plain words now; kept for the few true controls that are round.
pub const R_PILL: f32 = 6.0;
/// Thin bars and gauge cells.
pub const R_BAR: f32 = 2.0;

pub fn text_font(size: f32) -> egui::FontId {
    egui::FontId::proportional(ts(size))
}

pub fn heading_font(size: f32) -> egui::FontId {
    egui::FontId::new(ts(size), strong_family())
}

pub fn mono(size: f32) -> egui::FontId {
    egui::FontId::monospace(ts(size))
}

/// Warm panel style applied to a frame.
/// The gap between two panes side by side, the same as the gap between
/// the page list and the first pane, on every screen.
/// In the house it is a hairline: panes meet, divided, not boxed.
pub const GUTTER: f32 = 1.0;

/// The frame for a pane beside the main one (on its left or right): the
/// hairline between them. Put a `side_card` inside.
pub fn beside_frame(on_right: bool) -> egui::Frame {
    let mut m = egui::Margin::ZERO;
    if on_right {
        m.left = GUTTER;
    } else {
        m.right = GUTTER;
    }
    egui::Frame::none().fill(BG_LINE()).inner_margin(m)
}

/// A side pane (a list, the board, details): on the ground colour.
pub fn side_card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    pane(ui, BG_DEEP(), add)
}

/// A pane's card, filling all the room it's given: every pane on a screen
/// then starts and ends on the same lines.
pub fn full_card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    pane(ui, BG_PANEL(), add)
}

fn pane<R>(ui: &mut egui::Ui, fill: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let given = ui.available_rect_before_wrap();
    let r = panel_frame(fill).rounding(0.0).inner_margin(egui::Margin::symmetric(20.0, 16.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(ui.available_height());
        add(ui)
    });
    #[cfg(test)]
    CARDS.with(|c| c.borrow_mut().push((given, r.response.rect)));
    let _ = given;
    r.inner
}

#[cfg(test)]
thread_local! {
    /// Each card drawn this frame: the room it was given, and what it took.
    pub static CARDS: std::cell::RefCell<Vec<(egui::Rect, egui::Rect)>> = Default::default();
}

/// Whether there's room for something, with a little slack around the
/// edge: once shown it stays until the width drops below `edge`, and once
/// hidden it comes back only at `edge` plus 40, so resizing near the edge
/// never flickers it.
pub fn with_slack(shown: bool, width: f32, edge: f32) -> bool {
    if shown { width >= edge } else { width >= edge + 40.0 }
}

pub fn panel_frame(fill: Color32) -> egui::Frame {
    egui::Frame::none()
        .fill(fill)
        .rounding(0.0)
        .inner_margin(egui::Margin::symmetric(20.0, 16.0))
}

/// A group of content. In the house a group is set apart by space, not by
/// a box: the surface fills (the same as the pane) are left out, and only a
/// fill that means something (a wash, a state) is drawn.
pub fn card_frame(fill: Color32) -> egui::Frame {
    egui::Frame::none()
        .fill(quiet_fill(fill))
        .rounding(R_CARD)
        .inner_margin(egui::Margin::same(12.0))
}

/// The same, with an outline: kept only where the outline is the point (a
/// drop target, an input). Plain surfaces lose it.
pub fn card_frame_stroked(fill: Color32, line: Color32) -> egui::Frame {
    let plain = line == BG_LINE() && quiet_fill(fill) == Color32::TRANSPARENT;
    egui::Frame::none()
        .fill(quiet_fill(fill))
        .rounding(R_CARD)
        .stroke(if plain { Stroke::NONE } else { Stroke::new(1.0_f32, line) })
        .inner_margin(egui::Margin::same(12.0))
}

/// Surface fills draw nothing: the group sits straight on its pane.
/// Anything that floats over the window (a question, a sheet, a small
/// window): the panel colour, solid, with one hairline. The no-boxes rule
/// is for cards in a page; something floating needs its own ground, or its
/// words sit on whatever is behind.
/// The house's sheet: paper on a soft warm shadow, round corners, room
/// around the words. Every dialog, card and notice that floats uses it.
pub fn float_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_PANEL())
        .stroke(Stroke::new(1.0_f32, tinted(BG_LINE(), 120)))
        .rounding(R_SHEET)
        .shadow(sheet_shadow())
        .inner_margin(egui::Margin::symmetric(24.0, 20.0))
}

/// A sheet's corners.
pub const R_SHEET: f32 = 18.0;

/// Every plain button and field: soft, like the house's pills.
pub const R_BUTTON: f32 = 10.0;

/// The shadow under a sheet or menu: warm, wide and low.
pub fn sheet_shadow() -> egui::epaint::Shadow {
    egui::epaint::Shadow { offset: egui::vec2(0.0, 10.0), blur: 30.0, spread: 0.0, color: if is_dark() { rgba(0, 0, 0, 120) } else { rgba(70, 40, 12, 46) } }
}

/// What dims the house behind a sheet: a warm dusk, not a cold grey.
pub fn scrim() -> Color32 {
    if is_dark() { rgba(16, 9, 3, 165) } else { rgba(62, 38, 14, 92) }
}

fn quiet_fill(fill: Color32) -> Color32 {
    if fill == BG_CARD() || fill == BG_PANEL() || fill == BG_DEEP() {
        Color32::TRANSPARENT
    } else {
        fill
    }
}

/// A tag: plain coloured words, no pill behind them.
pub fn pill_frame(_line: Color32) -> egui::Frame {
    egui::Frame::none().inner_margin(egui::Margin::symmetric(2.0, 3.0))
}

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    // start from egui's look for the mode Rookery chose, never the one the
    // Mac happens to hand egui
    let dark = is_dark();
    style.visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    style.visuals.dark_mode = dark;
    style.visuals.override_text_color = Some(CREAM());
    style.visuals.panel_fill = BG_DEEP();
    style.visuals.window_fill = BG_PANEL();
    style.visuals.extreme_bg_color = BG_DEEP();
    style.visuals.faint_bg_color = BG_CARD_HI();
    style.visuals.window_stroke = Stroke::new(1.0_f32, BG_LINE());
    style.visuals.window_rounding = egui::Rounding::same(R_SHEET);
    style.visuals.menu_rounding = egui::Rounding::same(12.0);
    style.visuals.window_shadow = sheet_shadow();
    style.visuals.popup_shadow = sheet_shadow();
    style.visuals.window_stroke = Stroke::new(1.0_f32, tinted(BG_LINE(), 120));
    let a = AMBER();
    style.visuals.selection.bg_fill = rgba(a.r(), a.g(), a.b(), 70);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, AMBER());
    style.visuals.hyperlink_color = AMBER();

    let w = &mut style.visuals.widgets;

    w.noninteractive.bg_fill = BG_PANEL();
    w.noninteractive.weak_bg_fill = BG_PANEL();
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, BG_LINE());
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, CREAM());
    w.noninteractive.rounding = egui::Rounding::same(R_INNER);

    w.inactive.bg_fill = BG_DEEP();
    w.inactive.weak_bg_fill = BG_DEEP();
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0_f32, CREAM());
    w.inactive.rounding = egui::Rounding::same(R_BUTTON);

    w.hovered.bg_fill = BG_CARD_HI();
    w.hovered.weak_bg_fill = BG_CARD_HI();
    w.hovered.bg_stroke = Stroke::new(1.0_f32, BG_LINE());
    w.hovered.fg_stroke = Stroke::new(1.0_f32, CREAM());
    w.hovered.rounding = egui::Rounding::same(R_BUTTON);

    w.active.bg_fill = BG_LINE();
    w.active.weak_bg_fill = BG_LINE();
    w.active.bg_stroke = Stroke::new(1.0_f32, AMBER());
    w.active.fg_stroke = Stroke::new(1.0_f32, CREAM());
    w.active.rounding = egui::Rounding::same(R_BUTTON);

    w.open.bg_fill = BG_CARD();
    w.open.weak_bg_fill = BG_CARD();
    w.open.bg_stroke = Stroke::new(1.0_f32, AMBER());

    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.menu_margin = egui::Margin::same(10.0);
    style.spacing.scroll.bar_width = 8.0;

    style.text_styles.insert(egui::TextStyle::Heading, heading_font(26.0));
    style.text_styles.insert(egui::TextStyle::Body, text_font(14.0));
    style.text_styles.insert(egui::TextStyle::Button, text_font(14.0));
    style.text_styles.insert(egui::TextStyle::Small, text_font(11.5));
    style.text_styles.insert(egui::TextStyle::Monospace, mono(13.0));

    // egui follows the system theme by default and keeps a style per theme;
    // on a Mac in light mode that once gave white boxes with dark text on our
    // dark panels. Rookery picks the mode itself, so pin egui to one and give
    // both slots the same style.
    ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

#[cfg(test)]
mod tests {
    use super::*;

    // A Mac in light mode must still get Rookery's dark look, not egui's
    // light one (white boxes, dark text on dark panels).
    #[test]
    fn light_system_theme_still_gets_the_dark_look() {
        let ctx = egui::Context::default();
        apply(&ctx);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let s = ctx.style_of(theme);
            assert!(s.visuals.dark_mode);
            assert_eq!(s.visuals.panel_fill, BG_DEEP());
            // buttons sit on the ground colour (the surface is BG_CARD)
            assert_eq!(s.visuals.widgets.inactive.bg_fill, BG_DEEP());
            assert_eq!(s.visuals.override_text_color, Some(CREAM()));
        }
        assert_eq!(ctx.options(|o| o.theme_preference), egui::ThemePreference::Dark);
    }

    #[test]
    fn appearance_choice_decides_dark_or_light() {
        assert!(Appearance::Dark.wants_dark(Some(false)));
        assert!(!Appearance::Light.wants_dark(Some(true)));
        assert!(Appearance::System.wants_dark(Some(true)));
        assert!(!Appearance::System.wants_dark(Some(false)));
        assert!(!Appearance::System.wants_dark(None), "unknown Mac setting falls back to day");
        assert_eq!(Appearance::default(), Appearance::System);
    }
}

#[cfg(test)]
mod contrast_tests {
    use super::*;

    fn ratio(a: Color32, b: Color32) -> f64 {
        contrast(a, b)
    }

    #[test]
    fn faint_washes_stay_faint() {
        // 14 of 255 over a dark panel should barely move it
        let w = rgba(170, 162, 248, 14);
        assert!(w.r() <= 10 && w.b() <= 14, "{w:?}");
        assert_eq!(ts(14.0), 16.0, "body text at the default size");
        assert_eq!(ts(11.0), 15.0, "secondary text at the default size");
    }

    /// Every text colour reads at 4.5:1 or better on every surface, in both
    /// modes.
    #[test]
    fn text_colours_meet_four_and_a_half_to_one() {
        let mut bad = Vec::new();
        for dark in [true, false] {
            DARK.store(dark, Ordering::Relaxed);
            {
                let texts = [("CREAM", CREAM()), ("FOG", FOG()), ("DIM", DIM()), ("AMBER", AMBER()), ("LAUREL", LAUREL()), ("CORAL", CORAL()), ("IRIS", IRIS()), ("BLUE", BLUE()), ("EMBER", EMBER())];
                let grounds = [("DEEP", BG_DEEP()), ("PANEL", BG_PANEL()), ("CARD", BG_CARD()), ("CARD_HI", BG_CARD_HI()), ("EMBER_WASH", EMBER_WASH())];
                // the rail's marks on the rail, the main button's words on
                // its fill, and the needs-you button's words on the ember
                for (tn, t, g) in [("on_accent", on_accent(), accent_bright()), ("on_ember", on_ember(), EMBER())] {
                    let r = ratio(t, g);
                    if r < 4.5 {
                        bad.push(format!("{} {tn}: {r:.2}", if dark { "dark" } else { "light" }));
                    }
                }
                for (tn, t) in texts {
                    for (gn, g) in grounds {
                        let r = ratio(t, g);
                        if r < 4.5 {
                            bad.push(format!("{} {tn} on {gn}: {r:.2}", if dark { "dark" } else { "light" }));
                        }
                    }
                }
            }
        }
        DARK.store(true, Ordering::Relaxed);
        bad.sort();
        bad.dedup();
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}


// ------------------------------------------------------------ reduce motion

static MAC_REDUCE_MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The Mac's own Reduce Motion setting (System Settings > Accessibility >
/// Display), as last read. Calm motion is on whenever this is.
pub fn mac_reduces_motion() -> bool {
    MAC_REDUCE_MOTION.load(Ordering::Relaxed)
}

/// Read the setting again (cheap; done every few seconds so a change in
/// System Settings is followed without a restart).
pub fn read_mac_reduce_motion() {
    #[cfg(target_os = "macos")]
    {
        use objc2::runtime::{AnyObject, Bool};
        use objc2::{class, msg_send};
        // SAFETY: NSWorkspace.sharedWorkspace always exists in an app, and
        // accessibilityDisplayShouldReduceMotion is a plain BOOL getter.
        let on = unsafe {
            let ws: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
            if ws.is_null() {
                false
            } else {
                let b: Bool = msg_send![ws, accessibilityDisplayShouldReduceMotion];
                b.as_bool()
            }
        };
        MAC_REDUCE_MOTION.store(on, Ordering::Relaxed);
    }
}
