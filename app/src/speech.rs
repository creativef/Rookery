// Rookery — read an answer aloud with the Mac's own voice (`say`, the
// system's spoken-content voice; the text never leaves this Mac).

use std::io::Write;
use std::sync::Mutex;

static NOW: Mutex<Option<(u64, std::process::Child)>> = Mutex::new(None);

/// What gets spoken: the plain words, no markdown, no code blocks.
pub fn spoken(text: &str) -> String {
    let mut out = Vec::new();
    let mut code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            code = !code;
            if code {
                out.push("(code left out)".to_string());
            }
            continue;
        }
        if !code {
            out.push(crate::widgets::md_plain(line));
        }
    }
    out.join("\n").trim().to_string()
}

/// Which message is being read now, if any.
pub fn reading() -> Option<u64> {
    let mut g = NOW.lock().unwrap();
    if let Some((id, child)) = g.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            return Some(*id);
        }
        *g = None;
    }
    None
}

pub fn stop() {
    if let Some((_, mut c)) = NOW.lock().unwrap().take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// Read `text` aloud (stopping anything already being read).
pub fn read(id: u64, text: &str) {
    stop();
    if crate::demo_only() {
        return;
    }
    let Ok(mut child) = std::process::Command::new("/usr/bin/say").stdin(std::process::Stdio::piped()).spawn() else { return };
    if let Some(mut i) = child.stdin.take() {
        let _ = i.write_all(spoken(text).as_bytes());
    }
    *NOW.lock().unwrap() = Some((id, child));
}

/// "Read aloud" or "Stop reading", for a message.
pub fn link(ui: &mut egui::Ui, id: u64, text: &str) {
    if reading() == Some(id) {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        if crate::widgets::link(ui, "Stop reading").clicked() {
            stop();
        }
    } else if crate::widgets::link(ui, "Read aloud").on_hover_text("In the Mac's own voice. The text stays on this Mac.").clicked() {
        read(id, text);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_read_aloud_is_plain_words_without_code() {
        let s = super::spoken("**Done.** See `main.rs`:\n```rust\nfn main() {}\n```\nThat's it.");
        assert!(s.contains("Done.") && s.contains("That's it.") && s.contains("(code left out)"), "{s}");
        assert!(!s.contains("fn main") && !s.contains("**") && !s.contains("```"), "{s}");
    }
}
