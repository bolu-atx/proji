//! The unsent work on this Mac: the comment drafts and the changes to Jira that are saved in
//! `changes-<site>.sqlite` (`store/outbox.rs`). **This is the one place that looks at that file for
//! Disconnect.** Disconnect never removes the file or its lock file, so nothing in it is lost. The
//! look is a warning, not a refusal: it only tells the person what stays and what proji will not show
//! while it is disconnected. The file is read without changing it (`store::outbox::peek`).
//!
//! The sentences are made here, in Rust. They hold counts and the path, never a draft or a comment.

use std::path::Path;

use crate::store::outbox::peek::{Peek, Unsent, peek};

/// The warnings about the file at `changes`, one sentence each. Empty if there is no file, or it
/// holds nothing that is unsent. A test can pass its own check where a [`UnsentCheck`] is wanted.
///
/// [`UnsentCheck`]: super::disconnect::UnsentCheck
pub fn unsent_work(changes: &Path) -> Vec<String> {
    let (Some(parent), Some(name)) = (changes.parent(), changes.file_name()) else {
        return cannot_tell(changes);
    };
    // The folder is resolved once, as the store does, so that a link in the path to the folder is
    // not mistaken for a link in place of the file.
    let real = match std::fs::canonicalize(parent) {
        Ok(dir) => dir.join(name),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(_) => return cannot_tell(changes),
    };
    match peek(&real) {
        Peek::Missing => Vec::new(),
        Peek::CannotTell => cannot_tell(changes),
        Peek::Counts(counts) => sentences(counts, changes),
    }
}

fn cannot_tell(changes: &Path) -> Vec<String> {
    vec![format!(
        "proji cannot tell whether there is unsent work in {}. The file cannot be read now, or it comes from a newer proji. The file stays on this Mac. Disconnect does not remove it.",
        changes.display()
    )]
}

fn many(count: u64, one: &str, other: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { other })
}

fn sentences(counts: Unsent, changes: &Path) -> Vec<String> {
    if counts.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if counts.drafts > 0 {
        out.push(format!(
            "This Mac holds {} that you have not sent.",
            many(counts.drafts, "comment draft", "comment drafts")
        ));
    }
    if counts.open > 0 {
        out.push(format!(
            "{} to Jira {} still open.",
            many(counts.open, "change", "changes"),
            if counts.open == 1 { "is" } else { "are" }
        ));
    }
    if counts.unclear > 0 {
        out.push(format!(
            "{} of them {} unclear: proji does not know whether Jira got {}.",
            counts.unclear,
            if counts.unclear == 1 { "is" } else { "are" },
            if counts.unclear == 1 { "it" } else { "them" }
        ));
    }
    if counts.unreadable > 0 {
        out.push(format!(
            "{} cannot be read by this proji.",
            many(counts.unreadable, "saved change", "saved changes")
        ));
    }
    out.push(format!(
        "This work stays on this Mac in {}. proji does not show it while it is disconnected. It shows again if you connect the same site and the same account.",
        changes.display()
    ));
    out
}
