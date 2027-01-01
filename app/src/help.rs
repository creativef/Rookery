// Rookery — Help: short answers on one page, and what's new. Settings'
// search and the command palette (Cmd K) both find these topics.

use egui::RichText;

use crate::theme::*;

/// (title, words people might search for, the answer)
pub const TOPICS: &[(&str, &str, &str)] = &[
    ("Agents", "agent new make instructions role engine claude codex model", "An agent is a helper with a name, a job and its own folder. Make one with New agent: give it a name and say what it's for. It runs on Claude or Codex with your own sign-in, or on a key provider like OpenRouter."),
    ("Start a new conversation", "new conversation chat fresh start over clear topic idea earlier history back context", "New conversation, above an agent's chat or in its right-click menu, starts fresh: the agent doesn't see what you said before. The earlier conversation is kept; its name above the chat lists them all, and opening one carries on where it stopped. What the agent remembers, what it learned from you and its files belong to the agent, so they come along. Messages from routines, workflows and other agents go to the conversation that is open."),
    ("Rooms", "room channel group several agents mention @ who answers files board", "A room is one chat with several agents. Everyone answers in turn, or @mention one. Share files with the paperclip, pin notes to the board, and see what the room has cost under its name."),
    ("Ask first, and the other permissions", "permission ask first act freely full workspace allow card approve decline", "At Ask first an agent stops and shows a card before it changes a file, runs a command, opens a new site or uses a connector tool. Allow once, Always, or Decline. At Act freely it works inside its own folder without asking."),
    ("See what changed, and undo", "undo changes diff restore snapshot revert files", "When a job changes files in an agent's folder, the changes open beside its chat and stay until you close them (Esc). Drag the line to give either side more room. In a room, a card lists them instead. Undo puts the folder back; it never overwrites newer work without asking, and it doesn't undo git commits."),
    ("Cost and limits", "cost spend money dollars tokens usage limit cap budget daily", "Each answer shows what it cost when you hover it, and a room shows its total. Usage lists cost by agent and by room. Daily limits (Settings > General, and per agent) stop new runs when they're reached."),
    ("When a plan limit is reached", "usage limit rate limit plan session weekly reset wait resume continue claude codex quota", "A job moves to the agent's backup model if it has one. Otherwise it waits for the limit to reset, shown above the message box and in Work, and then carries on by itself. Try now starts it at once; Don't wait ends it. Rookery has to be open for it to carry on: if the time passes while it's closed, the job starts when you open it."),
    ("Teach a task by showing", "teach show record recording skill browser steps try once routine taught", "On an agent's page, or Library > Add-ons > Browsers, choose Teach a task: say what the result should be, then do it once in that agent's browser while Rookery notes the steps (never passwords, codes or card numbers; it stops by itself after 10 minutes). Check the steps, then have the agent draft a skill: only then do the steps go to its model provider. Approve it, Try it once with every step asking, and it can run as a routine or a workflow step. Paying, sending, deleting and publishing always ask."),
    ("Backups", "backup restore export import zip move another mac", "Rookery keeps a backup each day (the last 14). Settings > This Mac: Back up now, Restore (with a look at what a backup holds first), and Export or Import a zip. Exports leave keys out."),
    ("Connectors", "connector mcp github notion slack drive postgres database folder tools", "Library > Add-ons gives agents another service's tools. Pick who gets it: an agent, or everyone answering in a room. Secrets go in the Keychain. At Ask first each tool waits for your OK."),
    ("Routines and triggers", "routine schedule timer every day folder watch new file webhook script trigger closed background", "Schedule starts an agent task or a workflow at set times, when a new file arrives in a folder, or when a script on this Mac calls its webhook. Timed routines can also run while Rookery is closed (Settings > This Mac)."),
    ("Dictate, read aloud, paste a screenshot", "dictation voice microphone speak read aloud say screenshot paste picture image clipboard", "Press Fn twice in a message box to dictate (the microphone button shows how). Read aloud is under an answer, or in a room message's right-click menu. Cmd V with a picture on the clipboard attaches it."),
    ("Hidden instructions", "safety injection hidden instructions web page untrusted trust keys secrets", "What agents read (web pages, files, other agents' messages) is information, not orders. Rookery tells every agent so, quotes what others wrote, and takes keys out of anything an agent sends."),
    ("What every agent knows", "about me project facts shared notes context", "Settings > General > What every agent knows: a few lines about you and the project that every agent reads before its work."),
];

/// What's new in this version, newest first.
pub const WHATS_NEW: &[&str] = &[
    "New conversation: start fresh with an agent, and go back to earlier conversations when you like.",
    "A job stopped by a usage limit waits for the reset, then carries on by itself.",
    "An agent's changes open beside its chat when a job ends, and stay until you close them.",
    "Requests wait above the message box, one at a time.",
    "See what changed, and undo: a card after each run that changed files.",
    "What it cost: on every answer, every room, and Usage by room.",
    "Daily backups, Restore with a preview, and Export or Import a zip.",
    "Safer with what agents read: hidden instructions in pages and files are treated as information.",
    "Routines while Rookery is closed, and routines started by a new file or a webhook.",
    "Connectors: GitHub, Notion, Slack, Google Drive, Postgres, a folder, or your own command.",
    "Read aloud, a dictation button, pasted screenshots, dark-mode pictures.",
    "What every agent knows: notes about you and the project.",
];

/// The topics that match a search ("" matches all).
pub fn matching(q: &str) -> Vec<usize> {
    let q = q.trim().to_lowercase();
    (0..TOPICS.len())
        .filter(|&i| {
            let (t, w, body) = TOPICS[i];
            q.is_empty() || t.to_lowercase().contains(&q) || w.contains(q.as_str()) || body.to_lowercase().contains(&q)
        })
        .collect()
}

#[cfg(test)]
pub fn words() -> String {
    let mut s = String::from("help how what's new whats new changelog");
    for (t, w, _) in TOPICS {
        s.push(' ');
        s.push_str(&t.to_lowercase());
        s.push(' ');
        s.push_str(w);
    }
    s
}

/// The Help section of Settings.
pub fn page(ui: &mut egui::Ui, query: &str) {
    let shown = matching(query);
    if query.trim().is_empty() {
        crate::widgets::section_label(ui, "what's new");
        for line in WHATS_NEW {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("\u{2022}").color(AMBER()).size(crate::theme::ts(13.0)));
                ui.add(egui::Label::new(RichText::new(*line).color(CREAM()).size(crate::theme::ts(13.0))).wrap());
            });
        }
        ui.add_space(14.0);
    }
    crate::widgets::section_label(ui, if query.trim().is_empty() { "how do i" } else { "matching help" });
    for i in shown {
        let (title, _, body) = TOPICS[i];
        card_frame(BG_PANEL()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).color(CREAM()).size(crate::theme::ts(14.0)).strong());
            ui.add(egui::Label::new(RichText::new(body).color(FOG()).size(crate::theme::ts(12.5))).wrap());
        });
        ui.add_space(6.0);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn help_finds_topics_by_the_words_people_use() {
        assert_eq!(super::matching("").len(), super::TOPICS.len());
        let undo = super::matching("revert");
        assert!(undo.iter().any(|&i| super::TOPICS[i].0.contains("undo")), "{undo:?}");
        assert!(super::matching("webhook").iter().any(|&i| super::TOPICS[i].0.contains("Routines")));
        assert!(super::matching("zzzz-nothing").is_empty());
        assert!(super::words().contains("dictation"));
    }
}
