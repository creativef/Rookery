//! Files in rooms. You attach files to a room message; Rookery keeps one copy
//! for the room, and each agent that answers gets its own copy inside its
//! folder (rookery-inbox/room-<name>/), where it may read without asking.
//! Agents share files back with the share_file tool. Nothing leaves the Mac.

use std::path::{Component, Path, PathBuf};

use crate::model::{human_bytes, App, Attachment, Message, MsgKind, Speaker};

/// Files on one message, and the size of each (the same as agent messages).
pub const MAX_FILES: usize = crate::mail::MAX_FILES;
pub const MAX_BYTES: u64 = crate::mail::MAX_FILE_BYTES;

#[cfg(test)]
thread_local! {
    static TEST_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Run `f` with the shared-files folder at `root` (tests only).
#[cfg(test)]
pub fn with_root<T>(root: &Path, f: impl FnOnce() -> T) -> T {
    TEST_ROOT.with(|r| *r.borrow_mut() = Some(root.to_path_buf()));
    let out = f();
    TEST_ROOT.with(|r| *r.borrow_mut() = None);
    out
}

/// Where Rookery keeps shared files: in its own data folder, never anywhere
/// else. Tests use a temporary folder, never the real one.
pub fn root() -> PathBuf {
    #[cfg(test)]
    {
        if let Some(r) = TEST_ROOT.with(|r| r.borrow().clone()) {
            return r;
        }
        return std::env::temp_dir().join(format!("rookery-test-files-{}", std::process::id()));
    }
    #[allow(unreachable_code)]
    if crate::demo_only() {
        return std::env::temp_dir().join("rookery-demo-files").join("shared");
    }
    #[allow(unreachable_code)]
    crate::persist::data_dir().join("shared")
}

/// The full path of Rookery's copy of a shared file.
pub fn stored_path(a: &Attachment) -> Option<PathBuf> {
    let rel = a.stored.as_deref()?;
    // only ever below the root
    if Path::new(rel).components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    Some(root().join(rel))
}

/// Names that usually hold keys or passwords. Asked about before they go.
pub fn is_secret_name(name: &str) -> bool {
    let n = name.to_lowercase();
    let exact = ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", "credentials.json", "credentials", ".netrc", ".npmrc", ".pypirc", "secrets.json", "service-account.json", ".htpasswd"];
    let ext = [".pem", ".key", ".p12", ".pfx", ".keychain", ".keychain-db", ".kdbx", ".jks", ".keystore", ".gpg", ".asc", ".ovpn"];
    n == ".env"
        || n.starts_with(".env.")
        || n.ends_with(".env")
        || exact.contains(&n.as_str())
        || (["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"].iter().any(|k| n.starts_with(k)) && !n.ends_with(".pub"))
        || ext.iter().any(|e| n.ends_with(e))
}

/// A file name that is safe to put in a folder: the last part only, no
/// separators or control characters, never "." or "..", at most 120 chars.
pub fn clean_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let mut out: String = last.chars().map(|c| if c.is_control() || c == ':' { '_' } else { c }).collect();
    out = out.trim().to_string();
    while out.starts_with("..") {
        out.remove(0);
    }
    if out.is_empty() || out == "." {
        out = "file".into();
    }
    if out.chars().count() > 120 {
        let (stem, ext) = match out.rsplit_once('.') {
            Some((s, e)) if e.len() <= 10 => (s.to_string(), format!(".{e}")),
            _ => (out.clone(), String::new()),
        };
        out = stem.chars().take(120 - ext.chars().count()).collect::<String>() + &ext;
    }
    out
}

/// A room's name as a folder name: "# The Gambits" -> "the-gambits".
pub fn slug(name: &str) -> String {
    let s: String = name.trim().trim_start_matches('#').trim().to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if s.is_empty() {
        "room".into()
    } else {
        s.chars().take(40).collect()
    }
}

/// What happened to a file offered to the room's message box.
#[derive(Debug, PartialEq)]
pub enum Offered {
    Added(String),
    /// Looks like a secret: kept aside until the person says yes.
    Secret(String),
}

fn copy_or_link(src: &Path, dest: &Path) -> std::io::Result<()> {
    // a hard link costs no space; across disks it can't, so copy
    std::fs::hard_link(src, dest).or_else(|_| std::fs::copy(src, dest).map(|_| ()))
}

fn free_name(dir: &Path, name: &str) -> PathBuf {
    let mut dest = dir.join(name);
    let mut n = 2;
    while dest.exists() {
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (name.to_string(), String::new()),
        };
        dest = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    dest
}

impl App {
    /// Offer a file (picked, dropped or pasted) to the room's message box.
    /// `ok_secret`: the person already said yes to a secret-looking file.
    pub fn room_offer(&mut self, path: &Path, ok_secret: bool) -> Result<Offered, String> {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
        let meta = std::fs::metadata(path).map_err(|_| format!("{name} can't be read."))?;
        if meta.is_dir() {
            return Err(format!("{name} is a folder. Zip it first (in Finder: right-click, Compress), then attach the .zip."));
        }
        if meta.len() > MAX_BYTES {
            return Err(format!("{name} is {}. A file can be at most {}.", human_bytes(meta.len()), human_bytes(MAX_BYTES)));
        }
        let shown = path.to_string_lossy().to_string();
        if self.room_pending.iter().any(|a| a.path.as_deref() == Some(shown.as_str())) {
            return Ok(Offered::Added(name));
        }
        if self.room_pending.len() >= MAX_FILES {
            return Err(format!("A message carries at most {MAX_FILES} files. Send these first, then the rest."));
        }
        let mut a = Attachment::new(clean_name(&name), meta.len());
        a.path = Some(shown);
        if is_secret_name(&name) && !ok_secret {
            self.room_secret_ask = Some(a);
            return Ok(Offered::Secret(name));
        }
        self.room_pending.push(a);
        Ok(Offered::Added(name))
    }

    /// The person said yes to the secret-looking file: attach it.
    pub fn room_secret_yes(&mut self) {
        if let Some(a) = self.room_secret_ask.take() {
            if self.room_pending.len() < MAX_FILES {
                self.room_pending.push(a);
            }
        }
    }

    pub fn room_detach(&mut self, i: usize) {
        if i < self.room_pending.len() {
            self.room_pending.remove(i);
        }
    }

    /// Keep one copy of each file in the room's folder. Returns them as they
    /// go on the message: with where Rookery's copy is.
    pub fn store_room_files(&mut self, cid: u64, files: &[Attachment]) -> Result<Vec<Attachment>, String> {
        self.store_files(&format!("rooms/{cid}/files"), files)
    }

    fn store_files(&mut self, rel_dir: &str, files: &[Attachment]) -> Result<Vec<Attachment>, String> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        if files.len() > MAX_FILES {
            return Err(format!("A message carries at most {MAX_FILES} files."));
        }
        let dir = root().join(rel_dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make the room's files folder: {e}"))?;
        let mut out = Vec::new();
        for f in files {
            let src = f.path.as_deref().map(PathBuf::from).ok_or_else(|| format!("{} has no file behind it any more.", f.name))?;
            let meta = std::fs::metadata(&src).map_err(|_| format!("{} is gone from where it was. Attach it again.", f.name))?;
            if !meta.is_file() || meta.len() > MAX_BYTES {
                return Err(format!("{} can't be shared: it must be a file of at most {}.", f.name, human_bytes(MAX_BYTES)));
            }
            let dest = free_name(&dir, &clean_name(&f.name));
            std::fs::copy(&src, &dest).map_err(|e| format!("Couldn't keep a copy of {}: {e}", f.name))?;
            let file_name = dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let mut a = Attachment::new(file_name.clone(), meta.len());
            a.stored = Some(format!("{rel_dir}/{file_name}"));
            out.push(a);
        }
        Ok(out)
    }

    /// The files on the message this agent is answering in a room, copied
    /// into its folder now (also for members whose turn comes later), as
    /// lines for its prompt. Empty when there are none.
    pub fn room_files_for(&self, ci: usize, agent_id: u64) -> String {
        let Some(ch) = self.channels.get(ci) else { return String::new() };
        let Some(msg) = ch.messages.iter().rev().find(|m| m.speaker == Speaker::Me && m.kind == MsgKind::Text) else { return String::new() };
        if msg.attachments.is_empty() {
            return String::new();
        }
        let Some(a) = self.agent_by_id(agent_id) else { return String::new() };
        let base = crate::engines::expand_home(&a.workspace);
        crate::engines::make_agent_folder(&base);
        let sub = format!("room-{}", slug(&ch.name));
        let dir = base.join(crate::mail::INBOX).join(&sub);
        let mut lines = vec!["\nFiles shared with this message, copied into your folder (read them before you answer):".to_string()];
        let made = base.is_dir() && std::fs::create_dir_all(&dir).is_ok();
        for f in &msg.attachments {
            let Some(src) = stored_path(f) else { continue };
            let size = human_bytes(f.bytes);
            if made {
                let dest = dir.join(&f.name);
                let ok = dest.exists() || copy_or_link(&src, &dest).is_ok();
                if ok {
                    lines.push(format!("- {}/{sub}/{} ({}, {size})", crate::mail::INBOX, f.name, f.mime));
                    continue;
                }
            }
            lines.push(format!("- {} ({}, {size}; it couldn't be copied into your folder)", src.display(), f.mime));
        }
        lines.join("\n") + "\n"
    }

    /// An agent shares a file from its own folder: into the room it is
    /// answering in, or else into its chat with the person.
    pub fn share_file(&mut self, from: u64, path: &str, note: &str) -> Result<String, String> {
        let Some(i) = self.agents.iter().position(|a| a.id == from) else { return Err("That agent was deleted.".into()) };
        let base = crate::engines::expand_home(&self.agents[i].workspace);
        let base_real = base.canonicalize().map_err(|_| "Your folder isn't there, so there's nothing to share.".to_string())?;
        let given = path.trim();
        if given.is_empty() {
            return Err("Give the path of the file to share, inside your folder.".into());
        }
        let p = if Path::new(given).is_absolute() { PathBuf::from(given) } else { base.join(given) };
        // a link is refused outright, wherever it points
        if std::fs::symlink_metadata(&p).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            return Err(format!("{given} is a link. Share the file itself, from inside your folder."));
        }
        let real = p.canonicalize().map_err(|_| format!("There's no file at {given}."))?;
        if !real.starts_with(&base_real) {
            return Err(format!("{given} is outside your folder. You can only share files from inside it."));
        }
        let meta = std::fs::metadata(&real).map_err(|_| format!("There's no file at {given}."))?;
        if !meta.is_file() {
            return Err(format!("{given} is a folder. Zip it first, then share the .zip."));
        }
        if meta.len() > MAX_BYTES {
            return Err(format!("{given} is {}. A shared file can be at most {}.", human_bytes(meta.len()), human_bytes(MAX_BYTES)));
        }
        let name = real.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if is_secret_name(&name) {
            return Err(format!("{name} looks like it holds keys or passwords, so Rookery won't share it."));
        }
        if let Some(why) = crate::guard::secret_file(&real) {
            return Err(format!("{why}, so Rookery won't share it."));
        }
        let mut a = Attachment::new(clean_name(&name), meta.len());
        a.path = Some(real.to_string_lossy().to_string());
        let who = self.agents[i].name.clone();
        let text = note.trim().to_string();
        if let Some(cid) = self.job_room(from) {
            let ci = self.channels.iter().position(|c| c.id == cid).ok_or("That room is gone.")?;
            let stored = self.store_room_files(cid, &[a])?;
            let shown = stored[0].name.clone();
            self.seed_counter += 1;
            let id = self.seed_counter;
            let time = self.now_label();
            self.channels[ci].messages.push(Message { id, speaker: Speaker::Peer, who, text, kind: MsgKind::Text, time, delivered: true, attachments: stored });
            let room = self.channels[ci].name.clone();
            Ok(format!("Shared {shown} in {room}. Everyone there can open it."))
        } else {
            let stored = self.store_files(&format!("agents/{from}/files"), &[a])?;
            let shown = stored[0].name.clone();
            self.seed_counter += 1;
            let id = self.seed_counter;
            let time = self.now_label();
            self.agents[i].messages.push(Message { id, speaker: Speaker::Agent, who, text, kind: MsgKind::Text, time, delivered: true, attachments: stored });
            Ok(format!("Shared {shown} with the person in your chat."))
        }
    }

    /// How many files a room holds, counted without copying them.
    pub fn room_file_count(&self, ci: usize) -> usize {
        self.channels.get(ci).map_or(0, |ch| ch.messages.iter().map(|m| m.attachments.iter().filter(|a| a.stored.is_some()).count()).sum())
    }

    /// Every file shared in a room, newest first: (message id, who, time, file).
    pub fn room_files(&self, ci: usize) -> Vec<(u64, String, String, Attachment)> {
        let Some(ch) = self.channels.get(ci) else { return Vec::new() };
        let mut out = Vec::new();
        for m in ch.messages.iter().rev() {
            for a in m.attachments.iter().filter(|a| a.stored.is_some()) {
                out.push((m.id, m.who.clone(), m.time.clone(), a.clone()));
            }
        }
        out
    }

    /// Take a file out of the room: Rookery's copy is removed, and the
    /// message says it was. Copies already in agents' folders stay theirs.
    pub fn delete_room_file(&mut self, ci: usize, msg: u64, stored: &str) -> Result<String, String> {
        let ch = self.channels.get_mut(ci).ok_or("That room is gone.")?;
        let m = ch.messages.iter_mut().find(|m| m.id == msg).ok_or("That message is gone.")?;
        let k = m.attachments.iter().position(|a| a.stored.as_deref() == Some(stored)).ok_or("That file is already gone.")?;
        let a = m.attachments.remove(k);
        if let Some(p) = stored_path(&a) {
            let _ = std::fs::remove_file(p);
        }
        let note = format!("(removed {})", a.name);
        if m.text.trim().is_empty() {
            m.text = note;
        } else {
            m.text.push_str(&format!("\n{note}"));
        }
        Ok(format!("Removed {} from the room", a.name))
    }
}

/// Open a file in its own app, show it in Finder: macOS `open`.
pub fn open_file(p: &Path, reveal: bool) {
    let mut c = std::process::Command::new("open");
    if reveal {
        c.arg("-R");
    }
    let _ = c.arg(p).spawn();
}

/// A small PNG preview of an image, made once (macOS `sips` reads JPEG,
/// HEIC, GIF, WebP, TIFF and PNG) and kept in Rookery's own folder, never
/// beside the person's file.
/// (into a given folder: the worker thread is handed the folder, so it never
/// works out where Rookery's files live on its own)
fn thumbnail_in(src: &Path, dir: &Path) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let meta = std::fs::metadata(src).ok()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    src.hash(&mut h);
    meta.len().hash(&mut h);
    meta.modified().ok().hash(&mut h);
    let out = dir.join(format!("{:016x}.png", h.finish()));
    if out.exists() {
        return Some(out);
    }
    std::fs::create_dir_all(dir).ok()?;
    let ok = std::process::Command::new("sips")
        .args(["-s", "format", "png", "-Z", "640"])
        .arg(src)
        .arg("--out")
        .arg(&out)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    ok.then_some(out)
}

type Pending = std::sync::Arc<std::sync::Mutex<Option<Option<egui::ColorImage>>>>;

#[derive(Clone)]
enum Thumb {
    Making(Pending),
    Ready(Option<egui::TextureHandle>),
}

/// The picture of an image file, ready to draw: made once per file and kept.
/// The small copy is made and read on a worker thread, never on the one that
/// draws, so a big photo can't stall the window; until it's ready this gives
/// None and the card shows the file's icon.
pub fn texture(ctx: &egui::Context, src: &Path) -> Option<egui::TextureHandle> {
    let id = egui::Id::new(("file-thumb", src.to_path_buf()));
    // when each picture was last drawn, so ones out of sight can be let go
    let seen = egui::Id::new("file-thumbs-seen");
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.get_temp_mut_or_default::<std::collections::HashMap<egui::Id, f64>>(seen).insert(id, now));
    match ctx.data(|d| d.get_temp::<Thumb>(id)) {
        Some(Thumb::Ready(t)) => return t,
        Some(Thumb::Making(p)) => {
            let done = p.lock().ok().and_then(|mut g| g.take());
            let Some(img) = done else { return None };
            let t = img.map(|img| ctx.load_texture(format!("thumb-{}", src.display()), img, egui::TextureOptions::LINEAR));
            ctx.data_mut(|d| d.insert_temp(id, Thumb::Ready(t.clone())));
            return t;
        }
        None => {}
    }
    let pending: Pending = Default::default();
    ctx.data_mut(|d| d.insert_temp(id, Thumb::Making(pending.clone())));
    let (src, ctx, dir) = (src.to_path_buf(), ctx.clone(), root().join("thumbs"));
    std::thread::spawn(move || {
        let img = thumbnail_in(&src, &dir).and_then(|png| image::open(png).ok()).map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
        });
        if let Ok(mut g) = pending.lock() {
            *g = Some(img);
        }
        ctx.request_repaint();
    });
    None
}

/// Let go of pictures not drawn for a minute (made again if they come back
/// into sight), so a long session of photos doesn't keep growing.
pub fn forget_old_thumbs(ctx: &egui::Context) {
    let seen = egui::Id::new("file-thumbs-seen");
    let now = ctx.input(|i| i.time);
    let old: Vec<egui::Id> = ctx.data(|d| d.get_temp::<std::collections::HashMap<egui::Id, f64>>(seen)).map(|m| m.iter().filter(|(_, t)| now - **t > 60.0).map(|(id, _)| *id).collect()).unwrap_or_default();
    if old.is_empty() {
        return;
    }
    ctx.data_mut(|d| {
        for id in &old {
            // dropping the handle frees the texture
            d.remove::<Thumb>(*id);
        }
        let m = d.get_temp_mut_or_default::<std::collections::HashMap<egui::Id, f64>>(seen);
        old.iter().for_each(|id| {
            m.remove(id);
        });
    });
}

pub fn is_image(a: &Attachment) -> bool {
    a.mime.starts_with("image/") && a.mime != "image/svg+xml" || ["heic", "tif", "tiff"].iter().any(|e| a.name.to_lowercase().ends_with(e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_looking_names_are_caught_and_ordinary_ones_are_not() {
        for n in [".env", ".env.local", "prod.env", "id_rsa", "id_ed25519", "server.pem", "api.key", "cert.p12", "login.keychain-db", "credentials.json", "vault.kdbx"] {
            assert!(is_secret_name(n), "{n}");
        }
        for n in ["notes.txt", "id_rsa.pub", "keynote.key.txt", "report.pdf", "environment.md", "photo.jpg"] {
            assert!(!is_secret_name(n), "{n}");
        }
    }

    #[test]
    fn names_are_cleaned_so_no_path_escapes_the_folder() {
        assert_eq!(clean_name("../../etc/passwd"), "passwd");
        assert_eq!(clean_name("..\\..\\boot.ini"), "boot.ini");
        assert_eq!(clean_name(".."), "file");
        assert_eq!(clean_name("..hidden"), ".hidden");
        assert_eq!(clean_name("a:b\u{7}.txt"), "a_b_.txt");
        assert_eq!(clean_name(""), "file");
        let long = format!("{}.txt", "x".repeat(300));
        assert_eq!(clean_name(&long).chars().count(), 120);
        assert!(clean_name(&long).ends_with(".txt"));
        assert_eq!(slug("# The Gambits"), "the-gambits");
        let mut a = Attachment::new("x", 1);
        a.stored = Some("../../etc/passwd".into());
        assert!(stored_path(&a).is_none(), "a stored path never leaves the root");
    }
}

// ------------------------------------------------------------------ on screen

use crate::icons::Icon;
use crate::theme::*;
use egui::{RichText, Vec2};

/// The mark on a file's tile: "PDF", "TXT", "ZIP"…
fn mark(a: &Attachment) -> String {
    let ext = a.name.rsplit_once('.').map(|(_, e)| e.to_uppercase()).unwrap_or_default();
    if (1..=4).contains(&ext.len()) {
        ext
    } else {
        a.mark().to_string()
    }
}

/// A file's tile: its picture for an image, else its kind.
fn tile(ui: &mut egui::Ui, a: &Attachment, src: Option<&Path>, size: f32) -> egui::Rect {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let tex = src.filter(|_| is_image(a)).and_then(|p| texture(ui.ctx(), p));
    let p = ui.painter();
    match tex {
        Some(t) => {
            let ts = t.size_vec2();
            let s = (size / ts.x).max(size / ts.y);
            let shown = egui::Rect::from_center_size(r.center(), ts * s);
            let uv = egui::Rect::from_min_max(
                egui::pos2((shown.left() - r.left()).abs() / shown.width(), (shown.top() - r.top()).abs() / shown.height()),
                egui::pos2(1.0 - (shown.right() - r.right()).abs() / shown.width(), 1.0 - (shown.bottom() - r.bottom()).abs() / shown.height()),
            );
            p.add(egui::Shape::image(t.id(), r, uv, egui::Color32::WHITE));
            p.rect_stroke(r, R_INNER, egui::Stroke::new(1.0_f32, BG_LINE()));
        }
        None => {
            p.rect_filled(r, R_INNER, tinted(LAUREL(), 30));
            p.rect_stroke(r, R_INNER, egui::Stroke::new(1.0_f32, tinted(LAUREL(), 70)));
            p.text(r.center(), egui::Align2::CENTER_CENTER, mark(a), egui::FontId::new(ts(9.5).min(size * 0.3), strong_family()), legible(LAUREL()));
        }
    }
    r
}

fn one_line(ui: &egui::Ui, text: &str, font: egui::FontId, color: egui::Color32, w: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), egui::TextFormat::simple(font, color));
    job.wrap = egui::text::TextWrapping { max_width: w.max(10.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
    ui.fonts(|f| f.layout_job(job))
}

/// The cards under a message that carries files. Click opens a file (an
/// image opens large first); right-click: Reveal in Finder, Copy path, Save as.
pub fn cards(ui: &mut egui::Ui, files: &[Attachment], salt: u64) {
    let w = 230.0_f32.min(ui.available_width().max(140.0));
    let per = (((ui.available_width() + 6.0) / (w + 6.0)).floor() as usize).max(1);
    ui.spacing_mut().item_spacing.y = 6.0;
    for (row, chunk) in files.chunks(per).enumerate() {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for (j, a) in chunk.iter().enumerate() {
            let k = row * per + j;
            let src = stored_path(a);
            let id = egui::Id::new(("file-card", salt, k));
            let inner = egui::Frame::none()
                .fill(BG_CARD())
                .stroke(egui::Stroke::new(1.0_f32, BG_LINE()))
                .rounding(R_INNER)
                .inner_margin(egui::Margin::same(6.0))
                .show(ui, |ui| {
                    ui.set_width(w - 12.0);
                    ui.horizontal(|ui| {
                        tile(ui, a, src.as_deref(), 36.0);
                        let room = ui.available_width();
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let g = one_line(ui, &a.name, text_font(12.0), CREAM(), room);
                            ui.label(g);
                            let gone = src.as_ref().is_some_and(|p| !p.exists());
                            let sub = if gone { "removed".to_string() } else { a.size_label() };
                            ui.label(RichText::new(sub).color(DIM()).size(ts(10.5)));
                        });
                    });
                });
            let r = inner.response.rect;
            crate::work::spot_pub(format!("file-card:{}", a.name), r);
            let resp = ui.interact(r, id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            crate::widgets::named(ui, &resp, egui::WidgetType::Button, &format!("{}, {}: open it (more in its menu)", a.name, a.size_label()), None);
            if let Some(p) = src.clone().filter(|p| p.exists()) {
                if resp.clicked() {
                    if is_image(a) {
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("file-preview"), Some((p.clone(), a.name.clone()))));
                    } else {
                        open_file(&p, false);
                    }
                }
                resp.context_menu(|ui| menu(ui, &p, &a.name));
            }
        }
    });
    }
}

fn menu(ui: &mut egui::Ui, p: &Path, name: &str) {
    if ui.button("Open").clicked() {
        open_file(p, false);
        ui.close_menu();
    }
    if ui.button("Reveal in Finder").clicked() {
        open_file(p, true);
        ui.close_menu();
    }
    if ui.button("Copy path").clicked() {
        ui.ctx().copy_text(p.to_string_lossy().to_string());
        ui.close_menu();
    }
    if ui.button("Save as\u{2026}").clicked() {
        ui.close_menu();
        if let Some(dest) = rfd::FileDialog::new().set_title("Save a copy").set_file_name(name).save_file() {
            let _ = std::fs::copy(p, dest);
        }
    }
}

/// An image, large, over everything: click outside or Esc closes it.
pub fn preview(ctx: &egui::Context) {
    let id = egui::Id::new("file-preview");
    if let Some(start) = PREVIEW_AT_START.with(|c| c.borrow_mut().take()) {
        ctx.data_mut(|d| d.insert_temp(id, Some(start)));
    }
    let Some(Some((path, name))) = ctx.data(|d| d.get_temp::<Option<(PathBuf, String)>>(id)) else { return };
    let screen = ctx.screen_rect();
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    egui::Area::new(egui::Id::new("file-preview-area")).sense(crate::widgets::BLOCK).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let (all, bg) = ui.allocate_exact_size(screen.size(), crate::widgets::BLOCK);
        // the house dims behind a sheet of paper that holds the picture
        ui.painter().rect_filled(all, 0.0, crate::theme::scrim());
        let tex = texture(ctx, &path);
        let max = screen.size() * Vec2::new(0.78, 0.68);
        let size = tex.as_ref().map(|t| {
            let s = t.size_vec2();
            s * (max.x / s.x).min(max.y / s.y).min(1.6)
        }).unwrap_or(Vec2::new(320.0, 200.0));
        let foot = ts(16.0) + 34.0;
        let sheet = egui::Rect::from_center_size(screen.center(), Vec2::new(size.x.max(420.0) + 40.0, size.y + foot + 52.0));
        let shadow = crate::theme::sheet_shadow();
        ui.painter().add(shadow.as_shape(sheet, egui::Rounding::same(crate::theme::R_SHEET)));
        ui.painter().rect(sheet, crate::theme::R_SHEET, BG_PANEL(), egui::Stroke::new(1.0_f32, tinted(BG_LINE(), 120)));
        let r = egui::Rect::from_center_size(egui::pos2(sheet.center().x, sheet.top() + 20.0 + size.y / 2.0), size);
        if let Some(t) = &tex {
            ui.painter().image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        } else {
            ui.painter().rect_filled(r, R_INNER, BG_CARD());
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "No picture to show", egui::FontId::proportional(ts(15.0)), FOG());
        }
        let bar = egui::Rect::from_min_max(egui::pos2(sheet.left() + 20.0, r.bottom() + 14.0), egui::pos2(sheet.right() - 20.0, sheet.bottom() - 16.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
        child.add(egui::Label::new(RichText::new(&name).color(CREAM()).size(ts(16.0)).family(crate::theme::strong_family())).truncate());
        child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::icons::icon_button(ui, Icon::Cross, FOG(), 30.0, "Close (Esc)").clicked() {
                close = true;
            }
            if crate::widgets::action(ui, Icon::Viewfinder, "Show in Finder", FOG(), true).clicked() {
                open_file(&path, true);
            }
            if crate::widgets::action(ui, Icon::Play, "Open", AMBER(), true).clicked() {
                open_file(&path, false);
            }
        });
        let r = sheet;
        if bg.clicked() && !r.contains(ctx.input(|i| i.pointer.interact_pos().unwrap_or_default())) {
            close = true;
        }
    });
    if close {
        ctx.data_mut(|d| d.remove::<Option<(PathBuf, String)>>(id));
    }
}

/// Files picked with the paperclip, dropped on the room, or pasted as
/// paths: each is offered to the message box, and what went wrong is said.
pub fn offer_all(app: &mut App, paths: Vec<PathBuf>) {
    let mut added = Vec::new();
    for p in paths {
        match app.room_offer(&p, false) {
            Ok(Offered::Added(n)) => added.push(n),
            Ok(Offered::Secret(_)) => {}
            Err(e) => {
                app.say(e);
            }
        }
    }
    if added.len() > 1 {
        app.say(format!("{} files attached", added.len()));
    }
}

const CHIP_W: f32 = 214.0;

fn chips_per_row(width: f32) -> usize {
    (((width - 50.0 + 6.0) / (CHIP_W + 6.0)).floor() as usize).max(1)
}

/// The height the files above the message box take, so the chat leaves room.
pub fn composer_extra(app: &App, width: f32) -> f32 {
    let rows = app.room_pending.len().div_ceil(chips_per_row(width));
    let ask = if app.room_secret_ask.is_some() { 48.0 } else { 0.0 };
    rows as f32 * 50.0 + if rows > 0 { 4.0 } else { 0.0 } + ask
}

/// Above the room's message box: the files waiting to go (each with its
/// tile, name, size and ×), a question for a secret-looking file, and the
/// paperclip. Returns true when the paperclip was pressed.
pub fn composer_files(ui: &mut egui::Ui, app: &mut App) {
    if let Some(a) = app.room_secret_ask.clone() {
        egui::Frame::none().fill(tinted(CORAL(), 22)).rounding(R_INNER).inner_margin(egui::Margin::same(8.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{} looks like it holds keys or passwords. The agents that answer would get a copy. Share it anyway?", a.name)).color(CREAM()).size(ts(12.0)));
                if crate::widgets::action(ui, Icon::Check, "Share it", CORAL(), true).clicked() {
                    app.room_secret_yes();
                }
                if crate::widgets::quiet(ui, "Leave it out").clicked() {
                    app.room_secret_ask = None;
                }
            });
        });
        ui.add_space(4.0);
    }
    if app.room_pending.is_empty() {
        return;
    }
    let mut drop: Option<usize> = None;
    let chip_w = CHIP_W;
    let per = chips_per_row(ui.available_width());
    let n = app.room_pending.len();
    ui.spacing_mut().item_spacing.y = 6.0;
    for (row, chunk) in app.room_pending.chunks(per).enumerate() {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for (j, a) in chunk.iter().enumerate() {
            let k = row * per + j;
            let src = a.path.as_deref().map(PathBuf::from);
            egui::Frame::none().fill(BG_PANEL()).stroke(egui::Stroke::new(1.0_f32, BG_LINE())).rounding(R_INNER).inner_margin(egui::Margin::symmetric(6.0, 5.0)).show(ui, |ui| {
                ui.set_width(chip_w - 12.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    tile(ui, a, src.as_deref(), 26.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let g = one_line(ui, &a.name, text_font(11.5), CREAM(), 136.0);
                        ui.label(g);
                        ui.label(RichText::new(a.size_label()).color(DIM()).size(ts(10.0)));
                    });
                    ui.add_space((ui.available_width() - 18.0).max(0.0));
                    let x = crate::icons::icon_button(ui, Icon::Cross, FOG(), 18.0, &format!("Remove {}", a.name));
                    crate::work::spot_pub(format!("chip-remove:{}", a.name), x.rect);
                    if x.clicked() {
                        drop = Some(k);
                    }
                });
            });
        }
        if row == 0 {
            ui.add(egui::Label::new(RichText::new(format!("{n} of {MAX_FILES}")).color(DIM()).size(ts(10.5))).extend());
        }
    });
    }
    if let Some(k) = drop {
        app.room_detach(k);
    }
    ui.add_space(4.0);
}

/// While files are dragged over the window on a room, say where they go;
/// when they land, attach them.
pub fn drops(ctx: &egui::Context, app: &mut App, over: egui::Rect) {
    let sub = format!("Up to {MAX_FILES} files, {} MB each. They stay on this Mac.", MAX_BYTES / (1024 * 1024));
    let paths = drop_zone(ctx, over, "Drop files to share them in this room", &sub);
    if !paths.is_empty() {
        offer_all(app, paths);
    }
}

/// Files dropped on an agent's chat ride with the next message, as if picked
/// with the paperclip; folders and secret-looking files are turned away.
pub fn agent_drops(ctx: &egui::Context, app: &mut App, over: egui::Rect, name: &str) {
    let sub = format!("They go with your next message to {name}. They stay on this Mac.");
    let paths = drop_zone(ctx, over, "Drop files to attach them", &sub);
    let mut added = 0;
    for p in paths {
        let file = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if p.is_dir() {
            app.say(format!("{file} is a folder: drop the files inside it instead"));
            continue;
        }
        if is_secret_name(&file) {
            app.say(format!("{file} looks like a secret, so it wasn't attached. Use the paperclip if you mean to send it."));
            continue;
        }
        let Ok(meta) = std::fs::metadata(&p) else { continue };
        let mut a = crate::model::Attachment::new(file, meta.len());
        a.path = Some(p.to_string_lossy().to_string());
        match app.attach(a) {
            Ok(()) => added += 1,
            Err(e) => app.say(e.message()),
        }
    }
    if added > 0 {
        app.say(format!("{added} file{} attached", if added == 1 { "" } else { "s" }));
    }
}

/// While files are dragged over the window: a tinted card saying what a drop
/// will do. Gives the dropped files' paths.
pub(crate) fn drop_zone(ctx: &egui::Context, over: egui::Rect, title: &str, sub: &str) -> Vec<PathBuf> {
    let (hovering, dropped) = ctx.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.clone()));
    let hovering = hovering || DROP_HINT_AT_START.with(|c| c.get());
    if hovering {
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("room-drop"));
        let p = ctx.layer_painter(layer);
        let r = over.shrink(10.0);
        p.rect_filled(r, 14.0, BG_PANEL().gamma_multiply(0.96));
        p.rect_filled(r, 14.0, tinted(IRIS(), 40));
        let cr = egui::Rect::from_center_size(r.center() - Vec2::new(0.0, 44.0), Vec2::splat(44.0));
        crate::icons::draw(&p, cr, Icon::Paperclip, legible(IRIS()), 1.2);
        p.rect_stroke(r, 14.0, egui::Stroke::new(2.0_f32, IRIS()));
        p.text(r.center(), egui::Align2::CENTER_CENTER, title, egui::FontId::new(ts(16.0), strong_family()), legible(IRIS()));
        p.text(r.center() + Vec2::new(0.0, 26.0), egui::Align2::CENTER_CENTER, sub, egui::FontId::new(ts(12.0), egui::FontFamily::Proportional), FOG());
        crate::work::spot_pub("drop-hint".into(), r);
    }
    dropped.into_iter().filter_map(|f| f.path).collect()
}

/// The room's files, beside the chat: newest first, who shared each and
/// when, filtered by person; click opens, × removes after a yes.
pub fn panel(ui: &mut egui::Ui, app: &mut App, ci: usize) {
    let files = app.room_files(ci);
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
        crate::icons::draw(ui.painter(), r, Icon::Paperclip, LAUREL(), 1.0);
        ui.label(RichText::new("Files").color(CREAM()).size(ts(15.0)).family(strong_family()).strong());
        if !files.is_empty() {
            ui.label(RichText::new(format!("{}", files.len())).color(DIM()).size(ts(12.0)));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::icons::icon_button(ui, Icon::Cross, FOG(), 24.0, "Hide the files").clicked() {
                app.files_open = false;
            }
        });
    });
    ui.label(RichText::new("Everything shared in this room. It stays on this Mac; each agent that answers gets its own copy in its folder.").color(FOG()).size(ts(11.5)));
    ui.add_space(8.0);
    if files.is_empty() {
        ui.label(RichText::new("No files yet. Drop one on the room, or use the paperclip by the message box.").color(DIM()).size(ts(12.0)));
        return;
    }
    let fid = egui::Id::new(("files-filter", ci));
    let mut who: Option<String> = ui.data(|d| d.get_temp(fid)).unwrap_or(None);
    let mut people: Vec<String> = files.iter().map(|f| f.1.clone()).collect();
    people.dedup();
    people.sort();
    people.dedup();
    if people.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            if crate::widgets::chip_click(ui, None, "Everyone", IRIS(), who.is_none()) {
                who = None;
            }
            for p in &people {
                if crate::widgets::chip_click(ui, None, p, IRIS(), who.as_deref() == Some(p)) {
                    who = Some(p.clone());
                }
            }
        });
        ui.add_space(6.0);
        ui.data_mut(|d| d.insert_temp(fid, who.clone()));
    }
    let ask = egui::Id::new(("files-delete", ci));
    let asking: Option<(u64, String)> = ui.data(|d| d.get_temp(ask)).unwrap_or(None);
    let mut remove: Option<(u64, String)> = None;
    egui::ScrollArea::vertical().drag_to_scroll(false).auto_shrink([false, false]).show(ui, |ui| { crate::widgets::follow_focus(ui);
        for (msg, by, time, a) in files.iter().filter(|f| who.as_ref().is_none_or(|w| &f.1 == w)) {
            let src = stored_path(a);
            let stored = a.stored.clone().unwrap_or_default();
            let row = egui::Frame::none().fill(BG_CARD()).stroke(egui::Stroke::new(1.0_f32, BG_LINE())).rounding(R_INNER).inner_margin(egui::Margin::same(7.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    tile(ui, a, src.as_deref(), 34.0);
                    let room = ui.available_width() - 30.0;
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.set_width(room);
                        let g = one_line(ui, &a.name, text_font(12.0), CREAM(), room);
                        ui.label(g);
                        let g = one_line(ui, &format!("{by} \u{00b7} {time} \u{00b7} {}", a.size_label()), egui::FontId::proportional(ts(10.5)), DIM(), room);
                        ui.label(g);
                    });
                    if crate::icons::icon_button(ui, Icon::Cross, FOG(), 20.0, &format!("Remove {} from the room", a.name)).clicked() {
                        ui.data_mut(|d| d.insert_temp(ask, Some((*msg, stored.clone()))));
                    }
                });
                if asking.as_ref() == Some(&(*msg, stored.clone())) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Remove Rookery's copy? Copies already in agents' folders stay.").color(CORAL()).size(ts(11.0)));
                        if crate::widgets::action(ui, Icon::Cross, "Remove", CORAL(), true).clicked() {
                            remove = Some((*msg, stored.clone()));
                        }
                        if crate::widgets::quiet(ui, "Keep").clicked() {
                            ui.data_mut(|d| d.insert_temp::<Option<(u64, String)>>(ask, None));
                        }
                    });
                }
            });
            crate::work::spot_pub(format!("files-row:{}", a.name), row.response.rect);
            let open = ui.interact(row.response.rect.shrink2(Vec2::new(30.0, 0.0)), egui::Id::new(("files-open", ci, &stored)), egui::Sense::click());
            crate::widgets::named(ui, &open, egui::WidgetType::Button, &format!("{}, shared by {by} at {time}, {}: open it", a.name, a.size_label()), None);
            if let Some(p) = src.filter(|p| p.exists()) {
                if open.clicked() {
                    if is_image(a) {
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("file-preview"), Some((p.clone(), a.name.clone()))));
                    } else {
                        open_file(&p, false);
                    }
                }
                open.context_menu(|ui| menu(ui, &p, &a.name));
            }
            ui.add_space(5.0);
        }
    });
    if let Some((msg, stored)) = remove {
        ui.data_mut(|d| d.insert_temp::<Option<(u64, String)>>(ask, None));
        match app.delete_room_file(ci, msg, &stored) {
            Ok(m) | Err(m) => app.say(m),
        }
    }
}

/// Pictures of files in a room (`--view david-room-files…`): sample files in
/// a temporary folder, one message with files sent and answered with a file,
/// and three more waiting in the box.
pub fn demo_files(app: &mut App, ci: usize, view: &str) {
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join("rookery-demo-files"));
    let dir = std::env::temp_dir().join("rookery-demo-files").join("picked");
    let _ = std::fs::create_dir_all(&dir);
    let w = |n: &str, b: &[u8]| {
        let p = dir.join(n);
        let _ = std::fs::write(&p, b);
        p
    };
    let notes = w("launch-notes.md", b"# Launch\nThe launch date is 14 March.\n");
    let sales = w("q4-sales-by-product.csv", b"product,units\nmug,412\ntote,198\n");
    let pic = dir.join("best-seller-mockup.png");
    let _ = image::RgbaImage::from_fn(480, 320, |x, y| {
        let t = (x as f32 / 480.0, y as f32 / 320.0);
        let inside = (x as i32 - 240).pow(2) / 9 + (y as i32 - 170).pow(2) / 4 < 1600;
        if inside { image::Rgba([236, 228, 214, 255]) } else { image::Rgba([(40.0 + 60.0 * t.0) as u8, (70.0 + 50.0 * t.1) as u8, 110, 255]) }
    })
    .save(&pic);
    for a in &mut app.agents {
        let d = std::env::temp_dir().join("rookery-demo-files").join("agents").join(a.handle.trim_start_matches('@'));
        let _ = std::fs::create_dir_all(&d);
        a.workspace = d.to_string_lossy().to_string();
    }
    for p in [&pic, &notes] {
        let _ = app.room_offer(p, false);
    }
    let files = std::mem::take(&mut app.room_pending);
    let _ = app.send_to_room_files(ci, "@lark-chair-of-chess here's the mockup and the launch notes. What's the date, and which product should lead?", &files);
    let lark = app.agents[0].id;
    let qid = app.room_jobs.iter().find(|(_, (_, a))| *a == lark).map(|(q, _)| *q);
    let home = PathBuf::from(&app.agents[0].workspace);
    let _ = std::fs::write(home.join("top-5-ideas.md"), "# Top 5\n1. Mug + tote bundle\n");
    if let Some(q) = qid {
        if let Some(j) = app.agents[0].queue.iter_mut().find(|j| j.id == q) {
            j.state = crate::model::QueueState::Running;
        }
        let _ = app.share_file(lark, "top-5-ideas.md", "My top 5, ranked, for the board.");
        app.flow_job_text(q, "The notes say the launch is on **14 March**. Lead with the mug: it sold 412 last quarter, twice the tote. My ranked top 5 is in the file above.", true);
        app.flow_job_end(q, None);
        app.tick_rooms();
    }
    app.runs.clear();
    app.room_jobs.clear();
    app.channels[ci].round.clear();
    app.channels[ci].author_queue = 0;
    for p in [&sales, &pic, &notes] {
        let _ = app.room_offer(p, false);
    }
    app.channel_composer = "And here are the Q4 numbers".into();
    match view {
        "david-room-files-panel" => {
            app.files_open = true;
        }
        "david-room-preview" => {
            if let Some(a) = app.channels[ci].messages.iter().flat_map(|m| m.attachments.iter()).find(|a| is_image(a)) {
                if let Some(p) = stored_path(a) {
                    PREVIEW_AT_START.with(|c| *c.borrow_mut() = Some((p, a.name.clone())));
                }
            }
        }
        "david-room-drop" => {
            app.board_open = false;
            DROP_HINT_AT_START.with(|c| c.set(true));
        }
        _ => {
            app.board_open = false;
        }
    }
}

thread_local! {
    /// Pictures: open the image preview / show the drop hint on the first frame.
    pub static PREVIEW_AT_START: std::cell::RefCell<Option<(PathBuf, String)>> = const { std::cell::RefCell::new(None) };
    pub static DROP_HINT_AT_START: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
