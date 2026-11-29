//! Words for fake issue titles.

use crate::rng::Rng;

const VERBS: &[&str] = &[
    "Fix",
    "Add",
    "Remove",
    "Refactor",
    "Document",
    "Investigate",
    "Speed up",
    "Retry",
    "Validate",
    "Migrate",
    "Replace",
    "Cache",
    "Log",
    "Rename",
    "Test",
    "Review",
];

const THINGS: &[&str] = &[
    "the sync queue",
    "issue parents",
    "the login redirect",
    "rate limit handling",
    "the board column order",
    "sprint capacity",
    "label filters",
    "the timeline zoom",
    "saved views",
    "the audit log",
    "webhook retries",
    "the status icon",
    "keyboard shortcuts",
    "the search index",
    "date parsing",
    "the release notes",
    "the offline cache",
    "token refresh",
    "the import wizard",
    "empty states",
];

const CLAUSES: &[&str] = &[
    "when the network drops in the middle of a long running request",
    "after the user changes the project and the old results arrive late",
    "so that the selected issue stays visible while rows move around it",
    "because the previous fix only handled the case with a single parent",
    "and make sure nothing changes for people who use the keyboard only",
    "without blocking the window while the local database is busy",
    "for every project that uses a custom workflow with extra status names",
    "including the rare case where two links point at the same issue",
];

/// A title. About one in eight is long, to test truncation: from about 140 up to about 260
/// characters.
pub fn title(rng: &mut Rng) -> String {
    let mut title = format!("{} {}", rng.pick(VERBS), rng.pick(THINGS));
    if rng.below(8) == 0 {
        let target = rng.between(140, 260);
        while title.len() < target {
            title.push(' ');
            title.push_str(rng.pick(CLAUSES));
        }
    } else if rng.below(3) == 0 {
        title.push(' ');
        title.push_str(rng.pick(CLAUSES));
    }
    title
}
