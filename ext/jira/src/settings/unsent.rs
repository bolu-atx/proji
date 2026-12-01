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
    match look(changes) {
        Peek::Missing => Vec::new(),
        Peek::CannotTell => cannot_tell(changes),
        Peek::Counts(counts) => sentences(counts, changes),
    }
}

/// How many queued changes have left the queue to be sent (`Unsent::went_out`). A yes to Disconnect
/// says that what waits is not sent, so this must not change after it. 0 if nobody can tell:
/// the warnings say so then.
pub fn went_out(changes: &Path) -> u64 {
    match look(changes) {
        Peek::Counts(counts) => counts.went_out,
        Peek::Missing | Peek::CannotTell => 0,
    }
}

fn look(changes: &Path) -> Peek {
    let (Some(parent), Some(name)) = (changes.parent(), changes.file_name()) else {
        return Peek::CannotTell;
    };
    // The folder is resolved once, as the store does, so that a link in the path to the folder is
    // not mistaken for a link in place of the file.
    match std::fs::canonicalize(parent) {
        Ok(dir) => peek(&dir.join(name)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Peek::Missing,
        Err(_) => Peek::CannotTell,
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

/// The end of the one warning that Disconnect itself ends: after this app's session has stopped, its
/// queued changes are `NotSent`. See [`lasting`].
const CANCELLED: &str = "Disconnect cancels what waits, so it is not sent.";

/// The warnings that are still true after the queue was cancelled. A yes must fit them also then.
pub fn lasting(warnings: &[String]) -> Vec<String> {
    let lasts = |warning: &&String| !warning.ends_with(CANCELLED);
    warnings.iter().filter(lasts).cloned().collect()
}

fn sentences(counts: Unsent, changes: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if counts.queued > 0 {
        out.push(format!(
            "{} to be sent to Jira. {CANCELLED}",
            many(counts.queued, "change waits", "changes wait")
        ));
    }
    // What follows must not depend on the queued changes: it is compared after they are gone.
    let stays = Unsent {
        queued: 0,
        ..counts
    };
    if stays.is_empty() {
        return out;
    }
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
