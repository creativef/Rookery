// Rookery — save a conversation (an agent's chat or a room) as PDF,
// Markdown, plain text, CSV or HTML.
//
// Everything is written here, with no outside service: the PDF writer embeds
// the app's own font (Ubuntu Light, from egui) so any language in the Latin,
// Greek and Cyrillic ranges comes out right and the text can be searched and
// copied in the PDF.

use crate::model::{Message, MsgKind, Speaker};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Format {
    #[default]
    Pdf,
    Markdown,
    Text,
    Csv,
    Html,
}

impl Format {
    pub const ALL: [Format; 5] = [Format::Pdf, Format::Markdown, Format::Text, Format::Csv, Format::Html];
    pub fn label(self) -> &'static str {
        match self {
            Format::Pdf => "PDF",
            Format::Markdown => "Markdown",
            Format::Text => "Text",
            Format::Csv => "CSV",
            Format::Html => "HTML",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Markdown => "md",
            Format::Text => "txt",
            Format::Csv => "csv",
            Format::Html => "html",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Scope {
    #[default]
    All,
    /// Your last message and every answer after it.
    LastExchange,
    /// A room's board on its own, without the chat.
    BoardOnly,
}

/// What the save popover remembers between uses.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Prefs {
    pub format: Format,
    pub scope: Scope,
    pub notes: bool,
    pub reveal: bool,
    /// Rooms: add the board after the conversation.
    #[serde(default = "yes")]
    pub board: bool,
}

fn yes() -> bool {
    true
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { format: Format::Pdf, scope: Scope::All, notes: false, reveal: true, board: true }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub who: String,
    pub time: String,
    pub text: String,
    pub mine: bool,
    pub note: bool,
}

pub struct Doc {
    pub title: String,
    pub about: String,
    pub saved: String,
    pub entries: Vec<Entry>,
    /// A room's board notes, in column order.
    pub board: Vec<crate::board::Note>,
}

impl Doc {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.board.is_empty()
    }
}

/// The board's notes column by column, in the order they sit there.
fn board_by_column(d: &Doc) -> Vec<(crate::board::Column, Vec<&crate::board::Note>)> {
    crate::board::Column::ALL
        .iter()
        .map(|c| (*c, d.board.iter().filter(|n| n.column == *c).collect::<Vec<_>>()))
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

/// The messages worth saving, in order. `agent` names the agent whose own
/// replies carry no name (a chat with one agent).
pub fn entries(msgs: &[Message], agent: &str, scope: Scope, notes: bool) -> Vec<Entry> {
    let start = match scope {
        Scope::BoardOnly => return Vec::new(),
        Scope::All => 0,
        Scope::LastExchange => msgs
            .iter()
            .rposition(|m| m.speaker == Speaker::Me && m.kind == MsgKind::Text)
            .unwrap_or(0),
    };
    msgs[start..]
        .iter()
        .filter_map(|m| {
            let note = matches!(m.kind, MsgKind::Note | MsgKind::Compacted);
            let text = match m.kind {
                MsgKind::Text | MsgKind::Question => m.text.trim().to_string(),
                // who asked whom is the name; the message is the text
                MsgKind::Relay => m.text.trim().to_string(),
                MsgKind::Note | MsgKind::Compacted if notes => m.text.trim().to_string(),
                MsgKind::File => format!("(shared a file: {})", m.text.trim()),
                MsgKind::Changes => match crate::changes::parse_tag(&m.text).and_then(|(a, r)| crate::changes::load(a, r)) {
                    Some(s) => format!("({}: {})", crate::changes::line(&s), s.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>().join(", ")),
                    None => return None,
                },
                _ => return None,
            };
            // files that rode on the message, by name
            let text = if m.attachments.is_empty() {
                text
            } else {
                let names: Vec<String> = m.attachments.iter().map(|a| format!("{} ({})", a.name, a.size_label())).collect();
                let line = format!("(attached: {})", names.join(", "));
                if text.is_empty() { line } else { format!("{text}\n{line}") }
            };
            if text.is_empty() {
                return None;
            }
            let who = match m.speaker {
                Speaker::Me => "You".to_string(),
                Speaker::System => "Rookery".to_string(),
                Speaker::Agent if m.who.trim().is_empty() || m.who == "agent" => agent.to_string(),
                _ if m.who.trim().is_empty() => agent.to_string(),
                _ => m.who.clone(),
            };
            Some(Entry { who, time: m.time.clone(), text, mine: m.speaker == Speaker::Me, note })
        })
        .collect()
}

pub fn render(doc: &Doc, f: Format) -> Vec<u8> {
    match f {
        Format::Pdf => pdf(doc),
        Format::Markdown => markdown(doc).into_bytes(),
        Format::Text => text(doc).into_bytes(),
        Format::Csv => csv(doc).into_bytes(),
        Format::Html => html(doc).into_bytes(),
    }
}

/// "lark-chair-of-chess-2026-12-13"
pub fn file_stem(title: &str, date: &str) -> String {
    let s: String = title
        .trim()
        .trim_start_matches('#')
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    format!("{}-{date}", if s.is_empty() { "conversation" } else { &s })
}

fn markdown(d: &Doc) -> String {
    let mut s = format!("# {}\n\n", d.title);
    if !d.about.is_empty() {
        s.push_str(&format!("{}\n\n", d.about));
    }
    s.push_str(&format!("_Saved from Rookery, {}_\n\n---\n\n", d.saved));
    for e in &d.entries {
        if e.note {
            s.push_str(&format!("> {} ({})\n\n", e.text.replace('\n', "\n> "), e.time));
        } else {
            s.push_str(&format!("### {} \u{00b7} {}\n\n{}\n\n", e.who, e.time, e.text));
        }
    }
    if !d.board.is_empty() {
        if !d.entries.is_empty() {
            s.push_str("---\n\n");
        }
        s.push_str("## Board\n\n");
        for (c, notes) in board_by_column(d) {
            s.push_str(&format!("### {}\n\n", c.label()));
            for n in notes {
                s.push_str(&format!("- {} _({}, {})_\n", n.text.replace('\n', "\n  "), n.by, n.added));
            }
            s.push('\n');
        }
    }
    s
}

fn text(d: &Doc) -> String {
    let mut s = format!("{}\n", d.title);
    if !d.about.is_empty() {
        s.push_str(&format!("{}\n", d.about));
    }
    s.push_str(&format!("Saved from Rookery, {}\n\n", d.saved));
    for e in &d.entries {
        s.push_str(&format!("{} ({}):\n{}\n\n", e.who, e.time, e.text));
    }
    if !d.board.is_empty() {
        s.push_str("BOARD\n\n");
        for (c, notes) in board_by_column(d) {
            s.push_str(&format!("{}\n", c.label()));
            for n in notes {
                s.push_str(&format!("  - {} ({}, {})\n", n.text.replace('\n', "\n    "), n.by, n.added));
            }
            s.push('\n');
        }
    }
    s
}

fn csv_field(v: &str) -> String {
    // Spreadsheets run a cell that starts with = + - @ as a formula; a leading
    // quote keeps it plain text.
    let v = if v.starts_with(['=', '+', '-', '@']) { format!("'{v}") } else { v.to_string() };
    format!("\"{}\"", v.replace('"', "\"\""))
}

fn csv(d: &Doc) -> String {
    let mut s = String::from("time,who,kind,text\r\n");
    for e in &d.entries {
        let kind = if e.note { "note" } else if e.mine { "question" } else { "answer" };
        s.push_str(&format!("{},{},{},{}\r\n", csv_field(&e.time), csv_field(&e.who), kind, csv_field(&e.text)));
    }
    for (c, notes) in board_by_column(d) {
        for n in notes {
            let kind = format!("board {}", c.label().to_lowercase());
            s.push_str(&format!("{},{},{},{}\r\n", csv_field(&n.added), csv_field(&n.by), csv_field(&kind), csv_field(&n.text)));
        }
    }
    s
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A little Markdown for HTML: headings, lists, **bold**, `code`, paragraphs.
fn md_html(t: &str) -> String {
    let inline = |line: &str| -> String {
        let e = esc(line);
        let mut out = String::new();
        let mut bold = false;
        let mut code = false;
        let mut rest = e.as_str();
        while !rest.is_empty() {
            if !code && rest.starts_with("**") {
                out.push_str(if bold { "</strong>" } else { "<strong>" });
                bold = !bold;
                rest = &rest[2..];
            } else if rest.starts_with('`') {
                out.push_str(if code { "</code>" } else { "<code>" });
                code = !code;
                rest = &rest[1..];
            } else {
                let c = rest.chars().next().unwrap();
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        if code {
            out.push_str("</code>");
        }
        if bold {
            out.push_str("</strong>");
        }
        out
    };
    let mut html = String::new();
    let mut list: Option<&str> = None;
    let mut para: Vec<String> = Vec::new();
    let flush = |html: &mut String, para: &mut Vec<String>| {
        if !para.is_empty() {
            html.push_str(&format!("<p>{}</p>", para.join("<br>")));
            para.clear();
        }
    };
    for line in t.lines() {
        let l = line.trim_end();
        let tl = l.trim_start();
        let bullet = tl.strip_prefix("- ").or_else(|| tl.strip_prefix("* ")).or_else(|| tl.strip_prefix("\u{2022} "));
        let numbered = tl.split_once(". ").filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).map(|(_, r)| r);
        let kind = if bullet.is_some() { Some("ul") } else if numbered.is_some() { Some("ol") } else { None };
        if list.is_some() && kind != list {
            html.push_str(&format!("</{}>", list.unwrap()));
            list = None;
        }
        if let Some(k) = kind {
            flush(&mut html, &mut para);
            if list.is_none() {
                html.push_str(&format!("<{k}>"));
                list = Some(k);
            }
            html.push_str(&format!("<li>{}</li>", inline(bullet.or(numbered).unwrap())));
        } else if tl.starts_with('#') {
            flush(&mut html, &mut para);
            html.push_str(&format!("<h4>{}</h4>", inline(tl.trim_start_matches('#').trim())));
        } else if tl.is_empty() {
            flush(&mut html, &mut para);
        } else {
            para.push(inline(l));
        }
    }
    if let Some(k) = list {
        html.push_str(&format!("</{k}>"));
    }
    flush(&mut html, &mut para);
    html
}

fn html(d: &Doc) -> String {
    let mut body = String::new();
    for e in &d.entries {
        if e.note {
            body.push_str(&format!("<div class=\"note\">{} <span class=\"t\">{}</span></div>\n", esc(&e.text), esc(&e.time)));
        } else {
            body.push_str(&format!(
                "<section class=\"{}\"><header><b>{}</b> <span class=\"t\">{}</span></header>{}</section>\n",
                if e.mine { "me" } else { "them" },
                esc(&e.who),
                esc(&e.time),
                md_html(&e.text)
            ));
        }
    }
    if !d.board.is_empty() {
        body.push_str("<h2>Board</h2>\n<div class=\"board\">\n");
        for (c, notes) in board_by_column(d) {
            body.push_str(&format!("<div class=\"col {}\"><h3>{}</h3><ul>", c.label().to_lowercase(), c.label()));
            for n in notes {
                body.push_str(&format!("<li>{}<span class=\"by\">{}, {}</span></li>", esc(&n.text).replace('\n', "<br>"), esc(&n.by), esc(&n.added)));
            }
            body.push_str("</ul></div>\n");
        }
        body.push_str("</div>\n");
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>{t}</title><style>\
body{{font:16px/1.6 -apple-system,BlinkMacSystemFont,\"Segoe UI\",sans-serif;max-width:46rem;margin:3rem auto;padding:0 1.25rem;color:#1d2128;background:#fbfaf7}}\
h1{{font-size:1.6rem;margin:0 0 .25rem}}.about{{color:#4a535f;margin:0}}.saved{{color:#4a535f;font-size:.85rem;margin:.25rem 0 2rem}}\
section{{padding:.9rem 1.1rem;border-radius:12px;margin:0 0 .9rem;background:#fff;border:1px solid #e2ddd3}}\
section.me{{background:#f3efe8}}header{{margin-bottom:.35rem}}.t{{color:#5c6470;font-size:.85rem;margin-left:.4rem}}\
section p{{margin:.4rem 0}}code{{background:#eeeae2;padding:.05rem .3rem;border-radius:4px}}\
.note{{color:#4a535f;font-size:.9rem;text-align:center;margin:.5rem 0 1rem}}\
h2{{font-size:1.25rem;margin:2.5rem 0 1rem}}.board{{display:grid;grid-template-columns:repeat(auto-fit,minmax(12rem,1fr));gap:1rem}}\
.col h3{{font-size:.95rem;margin:0 0 .5rem}}.col ul{{list-style:none;padding:0;margin:0}}\
.col li{{background:#fff;border:1px solid #e2ddd3;border-left:3px solid #b07a12;border-radius:8px;padding:.55rem .75rem;margin:0 0 .5rem}}\
.col.next li{{border-left-color:#5b5bd6}}.col.done li{{border-left-color:#3f8a55;color:#4a535f}}.by{{display:block;color:#5c6470;font-size:.8rem;margin-top:.2rem}}\
@media (prefers-color-scheme:dark){{body{{background:#0f161f;color:#f7f0e4}}.about,.saved,.note,.by,.col.done li{{color:#aab6c4}}section,.col li{{background:#1f2a38;border-color:#364659}}section.me{{background:#18212d}}.t{{color:#aab6c4}}code{{background:#2b394a}}}}\
@media print{{body{{margin:0;background:#fff}}section{{break-inside:avoid}}}}\
</style></head><body>\n<h1>{t}</h1>\n{about}<p class=\"saved\">Saved from Rookery, {saved}</p>\n{body}</body></html>\n",
        t = esc(&d.title),
        about = if d.about.is_empty() { String::new() } else { format!("<p class=\"about\">{}</p>\n", esc(&d.about)) },
        saved = esc(&d.saved),
    )
}

// ------------------------------------------------------------------ PDF

/// Markdown marks a reader of a PDF shouldn't see.
fn plain(t: &str) -> String {
    t.lines()
        .map(|l| {
            let tl = l.trim_start();
            let indent = &l[..l.len() - tl.len()];
            let l = if let Some(r) = tl.strip_prefix("- ").or_else(|| tl.strip_prefix("* ")) {
                format!("{indent}\u{2022} {r}")
            } else if tl.starts_with('#') {
                tl.trim_start_matches('#').trim().to_string()
            } else {
                l.to_string()
            };
            l.replace("**", "").replace('`', "")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

struct Font<'a> {
    face: ttf_parser::Face<'a>,
    upem: f32,
}

impl<'a> Font<'a> {
    fn gid(&self, c: char) -> u16 {
        self.face
            .glyph_index(c)
            .or_else(|| self.face.glyph_index('?'))
            .map(|g| g.0)
            .unwrap_or(0)
    }
    /// Width in 1/1000 of the font size, as PDF counts it.
    fn w(&self, gid: u16) -> f32 {
        self.face.glyph_hor_advance(ttf_parser::GlyphId(gid)).unwrap_or(0) as f32 * 1000.0 / self.upem
    }
    fn width(&self, s: &str, size: f32) -> f32 {
        s.chars().map(|c| self.w(self.gid(c))).sum::<f32>() * size / 1000.0
    }
}

/// Lines no wider than `max` points, broken at spaces, long words split.
fn wrap(font: &Font, text: &str, size: f32, max: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let para = para.replace('\t', "    ");
        if para.trim().is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        for word in para.split(' ') {
            let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if font.width(&cand, size) <= max {
                line = cand;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            // a word wider than the line: split it
            let mut piece = String::new();
            for c in word.chars() {
                piece.push(c);
                if font.width(&piece, size) > max {
                    piece.pop();
                    out.push(std::mem::take(&mut piece));
                    piece.push(c);
                }
            }
            line = piece;
        }
        out.push(line);
    }
    out
}

struct Page {
    ops: String,
}

fn pdf(d: &Doc) -> Vec<u8> {
    let data = epaint_default_fonts::UBUNTU_LIGHT;
    let face = ttf_parser::Face::parse(data, 0).expect("the bundled font parses");
    let font = Font { upem: face.units_per_em() as f32, face };
    let (pw, ph, margin) = (595.0_f32, 842.0_f32, 56.0_f32);
    let width = pw - margin * 2.0;
    let mut used: std::collections::BTreeMap<u16, char> = std::collections::BTreeMap::new();
    let mut pages: Vec<Page> = vec![Page { ops: String::new() }];
    let mut y = ph - margin;

    let put = |pages: &mut Vec<Page>, y: &mut f32, s: &str, size: f32, x: f32, rgb: (f32, f32, f32), used: &mut std::collections::BTreeMap<u16, char>| {
        let lead = size * 1.45;
        if *y - lead < margin + 20.0 {
            pages.push(Page { ops: String::new() });
            *y = ph - margin;
        }
        *y -= lead;
        let mut hex = String::new();
        for c in s.chars() {
            let g = font.gid(c);
            used.entry(g).or_insert(c);
            hex.push_str(&format!("{g:04X}"));
        }
        let page = pages.last_mut().unwrap();
        page.ops.push_str(&format!(
            "{:.3} {:.3} {:.3} rg BT /F1 {size:.1} Tf 1 0 0 1 {x:.2} {:.2} Tm <{hex}> Tj ET\n",
            rgb.0, rgb.1, rgb.2, *y
        ));
    };

    let ink = (0.11, 0.13, 0.16);
    let grey = (0.33, 0.36, 0.40);
    let accent = (0.47, 0.30, 0.03);
    for l in wrap(&font, &d.title, 20.0, width) {
        put(&mut pages, &mut y, &l, 20.0, margin, ink, &mut used);
    }
    if !d.about.is_empty() {
        for l in wrap(&font, &d.about, 11.0, width) {
            put(&mut pages, &mut y, &l, 11.0, margin, grey, &mut used);
        }
    }
    put(&mut pages, &mut y, &format!("Saved from Rookery, {}", d.saved), 9.5, margin, grey, &mut used);
    y -= 14.0;
    for e in &d.entries {
        if e.note {
            for l in wrap(&font, &format!("{} ({})", e.text, e.time), 9.5, width - 40.0) {
                put(&mut pages, &mut y, &l, 9.5, margin + 20.0, grey, &mut used);
            }
            y -= 8.0;
            continue;
        }
        // keep the name with at least two lines of its answer
        if y - 11.0 * 1.45 * 3.0 < margin + 20.0 {
            pages.push(Page { ops: String::new() });
            y = ph - margin;
        }
        put(&mut pages, &mut y, &format!("{}  \u{00b7}  {}", e.who, e.time), 10.5, margin, if e.mine { grey } else { accent }, &mut used);
        y -= 2.0;
        for l in wrap(&font, &plain(&e.text), 11.0, width) {
            put(&mut pages, &mut y, &l, 11.0, margin, ink, &mut used);
        }
        y -= 12.0;
    }
    if !d.board.is_empty() {
        y -= 6.0;
        if y - 16.0 * 1.45 * 3.0 < margin + 20.0 {
            pages.push(Page { ops: String::new() });
            y = ph - margin;
        }
        put(&mut pages, &mut y, "Board", 16.0, margin, ink, &mut used);
        y -= 4.0;
        for (c, notes) in board_by_column(d) {
            if y - 12.0 * 1.45 * 3.0 < margin + 20.0 {
                pages.push(Page { ops: String::new() });
                y = ph - margin;
            }
            put(&mut pages, &mut y, c.label(), 12.0, margin, accent, &mut used);
            y -= 2.0;
            for n in notes {
                let lines = wrap(&font, &plain(&n.text), 11.0, width - 14.0);
                for (k, l) in lines.iter().enumerate() {
                    let text = if k == 0 { format!("\u{2022}  {l}") } else { l.clone() };
                    put(&mut pages, &mut y, &text, 11.0, if k == 0 { margin } else { margin + 14.0 }, ink, &mut used);
                }
                put(&mut pages, &mut y, &format!("{}, {}", n.by, n.added), 9.0, margin + 14.0, grey, &mut used);
                y -= 5.0;
            }
            y -= 6.0;
        }
    }
    // footers
    let n = pages.len();
    for (i, page) in pages.iter_mut().enumerate() {
        let footer = format!("{}  \u{00b7}  page {} of {n}", d.title, i + 1);
        let mut hex = String::new();
        for c in footer.chars() {
            let g = font.gid(c);
            used.entry(g).or_insert(c);
            hex.push_str(&format!("{g:04X}"));
        }
        page.ops.push_str(&format!("0.45 0.48 0.52 rg BT /F1 8.5 Tf 1 0 0 1 {margin:.2} 32 Tm <{hex}> Tj ET\n"));
    }

    // ---- write the file
    let mut out: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", offsets.len()).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    // object numbers: 1 catalog, 2 pages, 3 font, 4 cidfont, 5 descriptor,
    // 6 font file, 7 tounicode, then a content + page pair per page
    let first_page = 8;
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", first_page + i * 2 + 1)).collect();
    obj(&mut out, &mut offsets, b"<< /Type /Catalog /Pages 2 0 R >>");
    obj(&mut out, &mut offsets, format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).as_bytes());
    obj(&mut out, &mut offsets, b"<< /Type /Font /Subtype /Type0 /BaseFont /Ubuntu-Light /Encoding /Identity-H /DescendantFonts [4 0 R] /ToUnicode 7 0 R >>");
    let widths: String = used.keys().map(|g| format!("{g} [{:.0}]", font.w(*g))).collect::<Vec<_>>().join(" ");
    obj(
        &mut out,
        &mut offsets,
        format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Ubuntu-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 5 0 R /CIDToGIDMap /Identity /DW 500 /W [{widths}] >>"
        )
        .as_bytes(),
    );
    let bb = font.face.global_bounding_box();
    let k = 1000.0 / font.upem;
    obj(
        &mut out,
        &mut offsets,
        format!(
            "<< /Type /FontDescriptor /FontName /Ubuntu-Light /Flags 32 /FontBBox [{:.0} {:.0} {:.0} {:.0}] /ItalicAngle 0 /Ascent {:.0} /Descent {:.0} /CapHeight {:.0} /StemV 80 /FontFile2 6 0 R >>",
            bb.x_min as f32 * k,
            bb.y_min as f32 * k,
            bb.x_max as f32 * k,
            bb.y_max as f32 * k,
            font.face.ascender() as f32 * k,
            font.face.descender() as f32 * k,
            font.face.capital_height().unwrap_or(font.face.ascender()) as f32 * k,
        )
        .as_bytes(),
    );
    let mut ff = format!("<< /Length {} /Length1 {} >>\nstream\n", data.len(), data.len()).into_bytes();
    ff.extend_from_slice(data);
    ff.extend_from_slice(b"\nendstream");
    obj(&mut out, &mut offsets, &ff);
    // ToUnicode, so the text can be searched and copied
    let mut cmap = String::from("/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def /CMapName /Adobe-Identity-UCS def /CMapType 2 def 1 begincodespacerange <0000> <FFFF> endcodespacerange\n");
    let pairs: Vec<(&u16, &char)> = used.iter().collect();
    for chunk in pairs.chunks(100) {
        cmap.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (g, c) in chunk {
            let mut u = [0u16; 2];
            let hex: String = c.encode_utf16(&mut u).iter().map(|x| format!("{x:04X}")).collect();
            cmap.push_str(&format!("<{g:04X}> <{hex}>\n"));
        }
        cmap.push_str("endbfchar\n");
    }
    cmap.push_str("endcmap CMapName currentdict /CMap defineresource pop end end");
    obj(&mut out, &mut offsets, format!("<< /Length {} >>\nstream\n{cmap}\nendstream", cmap.len() + 0).as_bytes());
    for (i, page) in pages.iter().enumerate() {
        let content = format!("<< /Length {} >>\nstream\n{}\nendstream", page.ops.len(), page.ops);
        obj(&mut out, &mut offsets, content.as_bytes());
        let me = first_page + i * 2;
        obj(
            &mut out,
            &mut offsets,
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw} {ph}] /Resources << /Font << /F1 3 0 R >> >> /Contents {me} 0 R >>").as_bytes(),
        );
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1).as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(speaker: Speaker, who: &str, text: &str, kind: MsgKind) -> Message {
        Message { id: 0, speaker, who: who.into(), text: text.into(), kind, time: "13:47".into(), delivered: true, attachments: Vec::new() }
    }

    fn doc(scope: Scope, notes: bool) -> Doc {
        let msgs = vec![
            m(Speaker::Me, "You", "Introduce yourselves", MsgKind::Text),
            m(Speaker::Peer, "Wilma", "Hi, I'm **Wilma**.\n- copy\n- emails", MsgKind::Text),
            m(Speaker::System, "Rookery", "Lark couldn't answer", MsgKind::Note),
            m(Speaker::Agent, "", "tool output", MsgKind::ToolCall),
            m(Speaker::Me, "You", "=SUM(A1) \"quoted\", ok?", MsgKind::Text),
            m(Speaker::Agent, "", "Yes \u{2014} na\u{00ef}ve caf\u{00e9}, \u{0436}\u{0443}\u{043a} \u{1F600}", MsgKind::Text),
        ];
        Doc { title: "# The Gambits".into(), about: "Our open room".into(), saved: "13 Dec 2026, 14:20".into(), entries: entries(&msgs, "Lark", scope, notes), board: Vec::new() }
    }

    #[test]
    fn the_right_messages_are_kept() {
        let all = doc(Scope::All, false).entries;
        assert_eq!(all.len(), 4, "tool cards and notes are left out");
        assert_eq!(all[3].who, "Lark", "an agent's own replies carry its name");
        assert_eq!(doc(Scope::All, true).entries.len(), 5);
        let last = doc(Scope::LastExchange, false).entries;
        assert_eq!(last.len(), 2);
        assert!(last[0].mine && last[0].text.starts_with("=SUM"));
    }

    #[test]
    fn every_format_says_what_was_said() {
        let d = doc(Scope::All, true);
        let md = String::from_utf8(render(&d, Format::Markdown)).unwrap();
        assert!(md.contains("### Wilma \u{00b7} 13:47") && md.contains("> Lark couldn't answer"));
        let txt = String::from_utf8(render(&d, Format::Text)).unwrap();
        assert!(txt.contains("You (13:47):\nIntroduce yourselves"));
        let csv = String::from_utf8(render(&d, Format::Csv)).unwrap();
        assert!(csv.starts_with("time,who,kind,text\r\n"));
        assert!(csv.contains("\"'=SUM(A1) \"\"quoted\"\", ok?\""), "quotes doubled, formulas defused: {csv}");
        assert!(csv.contains(",answer,\"Hi, I'm **Wilma**.\n- copy\n- emails\""));
        let html = String::from_utf8(render(&d, Format::Html)).unwrap();
        assert!(html.contains("<strong>Wilma</strong>") && html.contains("<ul><li>copy</li><li>emails</li></ul>"));
        assert!(html.contains("&quot;quoted&quot;") && !html.contains("<script"));
        assert_eq!(file_stem("# The Gambits", "2026-12-13"), "the-gambits-2026-12-13");
    }

    #[test]
    fn the_board_goes_out_with_the_room_or_on_its_own() {
        use crate::board::{Column, Note};
        let note = |id, text: &str, column| Note { id, text: text.into(), column, by: "Wilma".into(), added: "14:02".into(), from_msg: None, ..Default::default() };
        let board = vec![note(1, "Mug + tote bundle", Column::Ideas), note(2, "=Price test", Column::Next), note(3, "Shop banner", Column::Done)];
        let d = Doc { board: board.clone(), ..doc(Scope::All, false) };
        let md = String::from_utf8(render(&d, Format::Markdown)).unwrap();
        assert!(md.contains("## Board") && md.contains("### Next\n\n- =Price test _(Wilma, 14:02)_"), "{md}");
        let txt = String::from_utf8(render(&d, Format::Text)).unwrap();
        assert!(txt.contains("BOARD") && txt.contains("  - Shop banner (Wilma, 14:02)"));
        let csv = String::from_utf8(render(&d, Format::Csv)).unwrap();
        assert!(csv.contains("\"board next\",\"'=Price test\""), "board rows, formula defused: {csv}");
        let html = String::from_utf8(render(&d, Format::Html)).unwrap();
        assert!(html.contains("<div class=\"col done\"><h3>Done</h3>") && html.contains("Mug + tote bundle"));
        let pdf = render(&d, Format::Pdf);
        assert!(pdf.ends_with(b"%%EOF\n"));
        // the board alone
        let only = Doc { entries: entries(&[], "Lark", Scope::BoardOnly, false), board, ..doc(Scope::All, false) };
        assert!(only.entries.is_empty() && !only.is_empty());
        assert_eq!(count_label(&only), "3 notes");
        assert_eq!(count_label(&d), "4 messages and 3 notes");
        assert!(String::from_utf8(render(&only, Format::Markdown)).unwrap().contains("## Board"));
    }

    #[test]
    fn the_pdf_is_a_real_pdf_with_searchable_text() {
        let d = doc(Scope::All, false);
        let pdf = render(&d, Format::Pdf);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        // the xref points at real objects (count in bytes: the font is binary)
        let find = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).rposition(|w| w == needle);
        let sx = find(&pdf, b"startxref\n").unwrap() + 10;
        let start: usize = std::str::from_utf8(&pdf[sx..]).unwrap().lines().next().unwrap().parse().unwrap();
        assert!(pdf[start..].starts_with(b"xref"));
        let first: usize = std::str::from_utf8(&pdf[start..start + 60]).unwrap().lines().nth(3).unwrap()[..10].parse().unwrap();
        assert!(pdf[first..].starts_with(b"1 0 obj"));
        let s = String::from_utf8_lossy(&pdf);
        // text can be copied out: the ToUnicode map knows the cyrillic letters
        assert!(s.contains("<0436>") && s.contains("/ToUnicode"));
        // long conversations get more pages
        let long = Doc { entries: (0..120).map(|i| Entry { who: "You".into(), time: "1".into(), text: format!("line {i}"), mine: true, note: false }).collect(), ..doc(Scope::All, false) };
        let s = String::from_utf8_lossy(&render(&long, Format::Pdf)).into_owned();
        assert!(s.matches("/Type /Page ").count() >= 3, "more than one page");
    }

    #[test]
    fn long_words_and_lines_wrap() {
        let face = ttf_parser::Face::parse(epaint_default_fonts::UBUNTU_LIGHT, 0).unwrap();
        let font = Font { upem: face.units_per_em() as f32, face };
        let lines = wrap(&font, &"word ".repeat(80), 11.0, 300.0);
        assert!(lines.len() > 3 && lines.iter().all(|l| font.width(l, 11.0) <= 300.0));
        let lines = wrap(&font, &"x".repeat(400), 11.0, 300.0);
        assert!(lines.len() > 3 && lines.iter().all(|l| font.width(l, 11.0) <= 300.0));
    }
}

// ------------------------------------------------------------------ the button

/// Which conversation the Save button saves.
#[derive(Clone, Copy)]
pub enum Target {
    Agent(usize),
    Room(usize),
}

fn today(fmt_long: bool) -> String {
    let t = crate::routines::local(crate::routines::now());
    if fmt_long {
        const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        format!("{} {} {}, {:02}:{:02}", t.mday, M[t.mon.clamp(0, 11) as usize], 1900 + t.year, t.hour, t.min)
    } else {
        format!("{}-{:02}-{:02}", 1900 + t.year, t.mon + 1, t.mday)
    }
}

/// The document for a target, as the person's settings ask for it.
pub fn build(app: &crate::model::App, target: Target) -> Option<Doc> {
    let p = &app.export;
    match target {
        Target::Agent(i) => {
            let a = app.agents.get(i)?;
            Some(Doc {
                title: a.name.clone(),
                about: a.role.clone(),
                saved: today(true),
                entries: entries(&a.messages, &a.name, if p.scope == Scope::BoardOnly { Scope::All } else { p.scope }, p.notes),
                board: Vec::new(),
            })
        }
        Target::Room(i) => {
            let c = app.channels.get(i)?;
            Some(Doc {
                title: c.name.trim_start_matches('#').trim().to_string(),
                about: c.topic.clone(),
                saved: today(true),
                entries: entries(&c.messages, "An agent", p.scope, p.notes),
                board: if p.board || p.scope == Scope::BoardOnly { crate::board::for_export(&c.board) } else { Vec::new() },
            })
        }
    }
}

/// Ask where, write the file, and show it in Finder if asked.
fn save(app: &mut crate::model::App, target: Target) {
    let Some(doc) = build(app, target) else { return };
    if doc.is_empty() {
        app.say("Nothing to save yet");
        return;
    }
    let f = app.export.format;
    let name = format!("{}.{}", file_stem(&doc.title, &today(false)), f.ext());
    let mut dialog = rfd::FileDialog::new().set_title("Save conversation").set_file_name(&name).add_filter(f.label(), &[f.ext()]);
    if let Ok(home) = std::env::var("HOME") {
        let downloads = std::path::Path::new(&home).join("Downloads");
        if downloads.is_dir() {
            dialog = dialog.set_directory(downloads);
        }
    }
    let Some(path) = dialog.save_file() else { return };
    match std::fs::write(&path, render(&doc, f)) {
        Ok(()) => {
            let file = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            app.say(format!("Saved {} as {file}", count_label(&doc)));
            if app.export.reveal && cfg!(target_os = "macos") {
                let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(&path).spawn();
            }
        }
        Err(e) => app.say(format!("Couldn't save: {e}")),
    }
}


/// What to save and how: shown under the save button, or inside a "…" menu.
pub fn panel(ui: &mut egui::Ui, app: &mut crate::model::App, target: Target) {
    use crate::theme::*;
    use egui::RichText;
    {
        ui.set_min_width(300.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.label(RichText::new("Save this conversation").color(CREAM()).size(ts(14.0)).family(crate::theme::strong_family()).strong());
        ui.label(RichText::new("Format").color(FOG()).size(ts(12.0)));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            for f in Format::ALL {
                let on = app.export.format == f;
                let b = ui.add(
                    egui::Button::new(RichText::new(f.label()).size(ts(12.5)).color(if on { CREAM() } else { FOG() }))
                        .fill(if on { BG_CARD_HI() } else { BG_CARD() })
                        .stroke(egui::Stroke::new(1.0_f32, if on { AMBER() } else { BG_LINE() }))
                        .rounding(R_CARD),
                );
                crate::widgets::named(ui, &b, egui::WidgetType::RadioButton, &format!("Format {}", f.label()), Some(on));
                if b.clicked() {
                    app.export.format = f;
                }
            }
        });
        ui.label(RichText::new("What to save").color(FOG()).size(ts(12.0)));
        ui.radio_value(&mut app.export.scope, Scope::All, RichText::new("The whole conversation").size(ts(13.0)));
        ui.radio_value(&mut app.export.scope, Scope::LastExchange, RichText::new("My last question and its answers").size(ts(13.0)));
        let room = matches!(target, Target::Room(_));
        if room {
            ui.radio_value(&mut app.export.scope, Scope::BoardOnly, RichText::new("Only the board").size(ts(13.0)));
            if app.export.scope != Scope::BoardOnly {
                ui.checkbox(&mut app.export.board, RichText::new("Add the board after the conversation").size(ts(13.0)));
            }
        } else if app.export.scope == Scope::BoardOnly {
            app.export.scope = Scope::All;
        }
        ui.checkbox(&mut app.export.notes, RichText::new("Include Rookery's notes (errors, hand-overs)").size(ts(13.0)));
        ui.checkbox(&mut app.export.reveal, RichText::new("Show the file in Finder afterwards").size(ts(13.0)));
        let doc = build(app, target);
        let count = doc.as_ref().map(|d| d.entries.len() + d.board.len()).unwrap_or(0);
        let what = doc.as_ref().map(count_label).unwrap_or_default();
        ui.horizontal(|ui| {
            let go = ui.add_enabled(
                count > 0,
                egui::Button::new(RichText::new(format!("Save as {}...", app.export.format.label())).size(ts(13.5)).color(on_accent()))
                    .fill(accent_bright())
                    .rounding(R_INNER)
                    .min_size(egui::vec2(140.0, 32.0)),
            );
            ui.label(RichText::new(if count == 0 { "Nothing to save yet".to_string() } else { what }).color(DIM()).size(ts(12.0)));
            if go.clicked() {
                ui.memory_mut(|m| m.close_popup());
                ui.close_menu();
                save(app, target);
            }
        });
    }
}

#[cfg(test)]
mod sample {
    /// Writes sample files for checking with real tools (run with --ignored).
    #[test]
    #[ignore]
    fn write_samples() {
        use super::*;
        let msgs = vec![
            Message { id: 0, speaker: Speaker::Me, who: "You".into(), text: "Hello all, please introduce yourselves to the new members.".into(), kind: MsgKind::Text, time: "13:47".into(), delivered: true, attachments: vec![] },
            Message { id: 1, speaker: Speaker::Peer, who: "Wilma Bookkeeper".into(), text: "Hello \u{2014} Wilma here, bookkeeper. Welcome to the club, everyone.\n\nA little about what I do: I write down every result. **Score sheets**, the ladder, the hall bookings and the tea money.\n\n- one\n- two".into(), kind: MsgKind::Text, time: "13:47".into(), delivered: true, attachments: vec![] },
        ];
        let mut many = Vec::new();
        for _ in 0..30 { many.extend(msgs.clone()); }
        let d = Doc { title: "The Gambits".into(), about: "This is the club room for planning the season.".into(), saved: "13 Dec 2026, 14:20".into(), entries: entries(&many, "Lark", Scope::All, false), board: Vec::new() };
        for f in Format::ALL {
            std::fs::write(format!("/tmp/sample.{}", f.ext()), render(&d, f)).unwrap();
        }
    }
}

/// "12 messages and 4 notes"
fn count_label(d: &Doc) -> String {
    let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    match (d.entries.len(), d.board.len()) {
        (m, 0) => plural(m, "message"),
        (0, b) => plural(b, "note"),
        (m, b) => format!("{} and {}", plural(m, "message"), plural(b, "note")),
    }
}
