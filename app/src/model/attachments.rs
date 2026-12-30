//! Files added to a message, and the limits they must meet.

use serde::{Deserialize, Serialize};

// ----------------------------------------------------------------- attachments
//
// The limits on files sent with a message.

/// Files that may ride on one message.
pub const MAX_ATTACHMENTS: usize = 10;
/// Files a draft may hold before sending.
pub const MAX_DRAFT_ATTACHMENTS: usize = 50;
/// Biggest single file (100 MiB).
pub const MAX_ATTACHMENT_BYTES: u64 = 104_857_600;
/// Biggest total across one message (262.144 MB, i.e. 250 MiB).
pub const MAX_ATTACHMENT_TOTAL_BYTES: u64 = 262_144_000;
/// A file name may be this long.
pub const MAX_ATTACHMENT_NAME: usize = 255;
/// A MIME type may be this long.
pub const MAX_MIME_TYPE: usize = 255;
/// A file path may be this long.
pub const MAX_ATTACHMENT_PATH: usize = 4096;

/// One file riding on a message or waiting in the composer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    pub bytes: u64,
    pub mime: String,
    /// Where it came from, when we know: a real path for a picked file.
    /// Never written to disk, so saved state never records a file's origin.
    #[serde(skip)]
    pub path: Option<String>,
    /// Where Rookery keeps its own copy, relative to the shared-files folder
    /// (rooms/<id>/files/<n>-<name>): files shared in a room, or by an agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stored: Option<String>,
}

impl Attachment {
    pub fn new(name: impl Into<String>, bytes: u64) -> Attachment {
        let name = name.into();
        let mime = guess_mime(&name);
        Attachment {
            name,
            bytes,
            mime,
            path: None,
            stored: None,
        }
    }

    /// "1.4 MB", as the file chips show it.
    pub fn size_label(&self) -> String {
        human_bytes(self.bytes)
    }

    /// The two-letter mark drawn on the chip: "PDF", "PN", "CS"…
    pub fn mark(&self) -> &'static str {
        match self.mime.as_str() {
            "application/pdf" => "PDF",
            "image/png" | "image/jpeg" | "image/gif" | "image/webp" => "IMG",
            "text/markdown" => "MD",
            "application/json" => "JS",
            "text/csv" => "CSV",
            "application/zip" => "ZIP",
            _ if self.mime.starts_with("text/") => "TXT",
            _ if self.mime.starts_with("image/") => "IMG",
            _ => "FILE",
        }
    }
}

pub fn human_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{} B", bytes)
    } else if b < KB * KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{:.1} MB", b / (KB * KB))
    }
}

/// A small, honest MIME guess from the extension. It only
/// sees the name it was given.
fn guess_mime(name: &str) -> String {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let m = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "csv" => "text/csv",
        "md" | "markdown" => "text/markdown",
        "txt" | "log" => "text/plain",
        "rs" => "text/x-rust",
        "py" => "text/x-python",
        "js" | "mjs" => "text/javascript",
        "ts" => "text/x-typescript",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "zip" => "application/zip",
        "toml" => "text/x-toml",
        "yaml" | "yml" => "text/x-yaml",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    };
    m.to_string()
}

/// Why a file cannot be added.
#[derive(Debug, PartialEq)]
pub enum AttachError {
    /// More than 10 on one message.
    TooMany,
    /// The file itself is over 100 MiB.
    FileTooLarge { bytes: u64 },
    /// The message's files would add up to more than 262.144 MB.
    TotalTooLarge { would_be: u64 },
    /// The name is empty or longer than 255 characters.
    BadName,
}

impl AttachError {
    pub fn message(&self) -> String {
        match self {
            AttachError::TooMany => format!(
                "That's {MAX_ATTACHMENTS} files already \u{2014} the most one message can carry."
            ),
            AttachError::FileTooLarge { bytes } => format!(
                "{} is over the {} limit for one file.",
                human_bytes(*bytes),
                human_bytes(MAX_ATTACHMENT_BYTES)
            ),
            AttachError::TotalTooLarge { would_be } => format!(
                "That would make {} in one message. The limit is {}.",
                human_bytes(*would_be),
                human_bytes(MAX_ATTACHMENT_TOTAL_BYTES)
            ),
            AttachError::BadName => {
                format!("A file name must be 1\u{2013}{MAX_ATTACHMENT_NAME} characters.")
            }
        }
    }
}

/// The checks a file must pass to join a list: name, type and path, then the
/// count (against `count_limit`), then the single-file cap, then the running
/// total. Returns the reason when it will not fit. The composer draft uses
/// MAX_DRAFT_ATTACHMENTS (50); a single message uses MAX_ATTACHMENTS (10).
pub(super) fn check_attachment_upto(
    list: &[Attachment],
    file: &Attachment,
    count_limit: usize,
) -> Result<(), AttachError> {
    let chars = file.name.chars().count();
    if chars == 0 || chars > MAX_ATTACHMENT_NAME {
        return Err(AttachError::BadName);
    }
    // The stored type and path are bounded too, so a long type can't slip in.
    if file.mime.chars().count() > MAX_MIME_TYPE {
        return Err(AttachError::BadName);
    }
    if let Some(path) = &file.path {
        if path.chars().count() > MAX_ATTACHMENT_PATH {
            return Err(AttachError::BadName);
        }
    }
    if list.len() >= count_limit {
        return Err(AttachError::TooMany);
    }
    if file.bytes > MAX_ATTACHMENT_BYTES {
        return Err(AttachError::FileTooLarge { bytes: file.bytes });
    }
    let total: u64 = list.iter().map(|a| a.bytes).sum::<u64>() + file.bytes;
    if total > MAX_ATTACHMENT_TOTAL_BYTES {
        return Err(AttachError::TotalTooLarge { would_be: total });
    }
    Ok(())
}

#[cfg(test)]
mod attachment_tests {
    use super::*;
    use crate::model::App;

    fn file(name: &str, bytes: u64) -> Attachment {
        Attachment::new(name, bytes)
    }

    /// A file joins a message only when it passes the 10-file message limit.
    fn check(list: &[Attachment], file: &Attachment) -> Result<(), AttachError> {
        check_attachment_upto(list, file, MAX_ATTACHMENTS)
    }

    #[test]
    fn the_limits_are_these_exact_numbers() {
        assert_eq!(MAX_ATTACHMENT_BYTES, 104_857_600);
        assert_eq!(MAX_ATTACHMENT_TOTAL_BYTES, 262_144_000);
        assert_eq!(MAX_ATTACHMENTS, 10);
        assert_eq!(MAX_DRAFT_ATTACHMENTS, 50);
        assert_eq!(MAX_ATTACHMENT_NAME, 255);
    }

    #[test]
    fn ten_files_fit_and_an_eleventh_is_refused() {
        let mut list = Vec::new();
        for i in 0..10 {
            let f = file(&format!("note{i}.txt"), 10);
            assert!(check(&list, &f).is_ok(), "file {i} should fit");
            list.push(f);
        }
        assert_eq!(list.len(), 10);
        assert_eq!(
            check(&list, &file("eleventh.txt", 10)),
            Err(AttachError::TooMany)
        );
    }

    #[test]
    fn a_file_over_100_mib_is_refused_and_exactly_100_mib_is_not() {
        let list = Vec::new();
        assert!(check(&list, &file("big.bin", 104_857_600)).is_ok());
        assert_eq!(
            check(&list, &file("bigger.bin", 104_857_601)),
            Err(AttachError::FileTooLarge { bytes: 104_857_601 })
        );
    }

    #[test]
    fn the_running_total_stops_at_262_144_000_bytes() {
        // Three files just under 100 MiB fill it up.
        let mut list = vec![file("a.bin", 104_857_600), file("b.bin", 104_857_600)];
        assert!(check(&list, &file("c.bin", 52_428_800)).is_ok());
        list.push(file("c.bin", 52_428_800));
        // Total is now 262,144,000: exactly full, so anything more is refused.
        assert_eq!(list.iter().map(|a| a.bytes).sum::<u64>(), 262_144_000);
        assert_eq!(
            check(&list, &file("d.bin", 1)),
            Err(AttachError::TotalTooLarge { would_be: 262_144_001 })
        );
    }

    #[test]
    fn names_are_bounded_and_never_empty() {
        let list = Vec::new();
        assert_eq!(
            check(&list, &file("", 1)),
            Err(AttachError::BadName)
        );
        let ok = "x".repeat(255);
        assert!(check(&list, &file(&ok, 1)).is_ok());
        let too_long = "x".repeat(256);
        assert_eq!(
            check(&list, &file(&too_long, 1)),
            Err(AttachError::BadName)
        );
    }

    #[test]
    fn sizes_and_marks_read_like_the_originals_chips() {
        assert_eq!(file("a.txt", 512).size_label(), "512 B");
        assert_eq!(file("a.txt", 2048).size_label(), "2 KB");
        assert_eq!(file("a.pdf", 1_468_006).size_label(), "1.4 MB");
        assert_eq!(file("a.pdf", 1).mark(), "PDF");
        assert_eq!(file("shot.png", 1).mark(), "IMG");
        assert_eq!(file("notes.md", 1).mark(), "MD");
        assert_eq!(file("data.csv", 1).mark(), "CSV");
        assert_eq!(file("thing.zzz", 1).mark(), "FILE");
    }

    #[test]
    fn a_draft_holds_fifty_files_and_refuses_the_fifty_first() {
        let mut a = App::demo();
        // The app starts with two files already waiting; clear them so the
        // ceiling is measured from empty.
        a.pending.clear();
        for i in 0..MAX_DRAFT_ATTACHMENTS {
            assert!(a.attach(file(&format!("f{i}.txt"), 1)).is_ok(), "file {i} should fit");
        }
        assert_eq!(a.pending.len(), MAX_DRAFT_ATTACHMENTS);
        assert_eq!(a.attach(file("over.txt", 1)), Err(AttachError::TooMany));
    }

    #[test]
    fn sending_keeps_only_ten_files_on_the_message() {
        let mut a = App::demo();
        a.show_placeholders = true;
        a.pending.clear();
        a.agents[0].draft = "carry these".into();
        for i in 0..12 {
            a.attach(file(&format!("f{i}.txt"), 1)).unwrap();
        }
        a.send_composer();
        let sent = a.agents[0].messages.last().unwrap();
        assert_eq!(sent.attachments.len(), MAX_ATTACHMENTS);
        assert_eq!(a.pending.len(), 2);
    }
}
