//! The filters of the list (story 4.3): a pure module that takes plain data.
//!
//! Choices of one type are combined with OR. Different types are combined with AND. A type with no
//! choice does not filter. A choice is an ID with a prefix, so an ID can never be mistaken for the
//! "none" choice (`none`, which means no assignee, no label or no version):
//!
//! | Type | Choice ID | What it matches |
//! | --- | --- | --- |
//! | Status | `status:<category>:<name>` (the ID of the status group) | status name AND category |
//! | Assignee | `user:<account ID>` | the assignee's account ID |
//! | Label | `label:<label>` | one label of the issue |
//! | Version | `version:<version ID>` | one fix version, by ID (never by name) |
//! | Blocked | `blocked:blocked`, `blocked:blocking`, `blocked:unknown` | the row shows that marker |
//!
//! The Blocked type reads the same [`Flags`] that make the row markers (`blocks.rs`), so a filter
//! and a marker cannot disagree: a done issue with open blockers is not "Blocked". It has no
//! "none" choice: a saved `none` there matches nothing.
//!
//! Unknown data matches nothing: an issue whose versions were never synced is not "No version" and
//! matches no version. A choice that matches no issue (it was removed, or the text is bad) matches
//! nothing.
//!
//! The epic type (`epic:<issue ID>`, story 5.2) is offered only by the timeline: `KINDS` is what the
//! list offers, `ALL_KINDS` is what matching knows. A choice includes the epic and every issue below it;
//! `none` matches an issue that is known to have no epic above it (`views/epic.rs`).
//!
//! The progress type (`progress:open`, `progress:done`) and the level type (`level:<hierarchy level>`,
//! such as `level:1` for epics) are offered only by the timeline too. Progress reads the status category
//! (`done` is done, any other known category is open); level reads the issue type's hierarchy level. An
//! issue with no category or no level matches no choice of that type. Neither type has a "none".
//!
//! To add a type (blocked): add a [`FilterKind`], a field of [`Filters`] and [`Facts`], and an
//! arm in [`values`], [`Filters::chosen`] and `choices.rs`. The matching code does not change.

use nsh_core::prelude::*;

use crate::views::blocks::Flags;

/// The choice IDs of the Blocked type.
pub const BLOCKED: &str = "blocked:blocked";
/// The issue blocks unfinished work.
pub const BLOCKING: &str = "blocked:blocking";
/// The blocked state is not known.
pub const UNKNOWN: &str = "blocked:unknown";

/// The choice that means "no assignee", "no label" or "no version".
pub const NONE: &str = "none";

/// A type of filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum FilterKind {
    /// The status, by name and category.
    Status,
    /// The assignee, by account ID.
    Assignee,
    /// A label.
    Label,
    /// A fix version, by ID.
    Version,
    /// The blocked state: blocked, blocking or unknown.
    Blocked,
    /// An epic, by the issue ID: the epic and everything below it. The timeline only.
    Epic,
    /// Done or not done, by the status category. The timeline only.
    Progress,
    /// The issue type's hierarchy level (epic, story, subtask). The timeline only.
    Level,
}

/// The choice of the progress type for issues that are not done.
pub const OPEN: &str = "progress:open";
/// The choice of the progress type for done issues.
pub const DONE: &str = "progress:done";

/// Every type that the list offers, in the order the menu shows them.
pub const KINDS: [FilterKind; 5] = [
    FilterKind::Status,
    FilterKind::Assignee,
    FilterKind::Label,
    FilterKind::Version,
    FilterKind::Blocked,
];

/// Every type that matching knows. The epic type is not in `KINDS`: the list does not offer it, so its
/// list of choices is always empty there.
pub const ALL_KINDS: [FilterKind; 8] = [
    FilterKind::Status,
    FilterKind::Assignee,
    FilterKind::Label,
    FilterKind::Version,
    FilterKind::Blocked,
    FilterKind::Epic,
    FilterKind::Progress,
    FilterKind::Level,
];

/// The types that the timeline offers, in the order its menu shows them.
pub const TIMELINE_KINDS: [FilterKind; 4] = [
    FilterKind::Label,
    FilterKind::Epic,
    FilterKind::Progress,
    FilterKind::Level,
];

/// The types that the relation map offers.
pub const MAP_KINDS: [FilterKind; 2] = [FilterKind::Label, FilterKind::Epic];

/// The chosen values of each type. TSX saves and sends these IDs, never names.
#[derive(Debug, Clone, Default, PartialEq, Eq, JsObject)]
pub struct Filters {
    /// Chosen status IDs.
    pub statuses: Vec<String>,
    /// Chosen assignee IDs, and `none`.
    pub assignees: Vec<String>,
    /// Chosen label IDs, and `none`.
    pub labels: Vec<String>,
    /// Chosen version IDs, and `none`.
    pub versions: Vec<String>,
    /// Chosen blocked choices (`blocked:blocked`, `blocked:blocking`, `blocked:unknown`).
    pub blocked: Vec<String>,
    /// Chosen epic choices (`epic:<issue ID>`), and `none`. The timeline only.
    pub epics: Vec<String>,
    /// Chosen progress choices (`progress:open`, `progress:done`). The timeline only.
    pub progress: Vec<String>,
    /// Chosen level choices (`level:<hierarchy level>`). The timeline only.
    pub levels: Vec<String>,
}

impl Filters {
    /// The chosen IDs of one type.
    pub fn chosen(&self, kind: FilterKind) -> &[String] {
        match kind {
            FilterKind::Status => &self.statuses,
            FilterKind::Assignee => &self.assignees,
            FilterKind::Label => &self.labels,
            FilterKind::Version => &self.versions,
            FilterKind::Epic => &self.epics,
            FilterKind::Blocked => &self.blocked,
            FilterKind::Progress => &self.progress,
            FilterKind::Level => &self.levels,
        }
    }

    /// A copy with only the types in `kinds`. A view uses it on filters that it loaded: a type that the
    /// view does not offer must never filter there, because it would hide issues with no chip to remove.
    pub fn only(&self, kinds: &[FilterKind]) -> Filters {
        let keep = |kind: FilterKind| {
            if kinds.contains(&kind) {
                self.chosen(kind).to_vec()
            } else {
                Vec::new()
            }
        };
        Filters {
            statuses: keep(FilterKind::Status),
            assignees: keep(FilterKind::Assignee),
            labels: keep(FilterKind::Label),
            versions: keep(FilterKind::Version),
            blocked: keep(FilterKind::Blocked),
            epics: keep(FilterKind::Epic),
            progress: keep(FilterKind::Progress),
            levels: keep(FilterKind::Level),
        }
    }

    /// True if at least one choice is made.
    pub fn is_active(&self) -> bool {
        ALL_KINDS.iter().any(|&kind| !self.chosen(kind).is_empty())
    }
}

/// What the filters need to know about one issue.
#[derive(Debug, Clone)]
pub struct Facts<'a> {
    /// The ID of the issue's status group.
    pub status: String,
    /// The assignee's account ID, if the issue has one.
    pub assignee: Option<&'a str>,
    /// The labels.
    pub labels: &'a [String],
    /// The IDs of the fix versions. `None` is unknown, `Some(&[])` is none.
    pub versions: Option<Vec<&'a str>>,
    /// Which blocker markers the row shows.
    pub blocks: Flags,
    /// The IDs of the epics the issue is in or below. `None` is unknown (the chain of parents is
    /// broken or the issue is not in a timeline), `Some(&[])` is none. See `views/epic.rs`.
    pub epics: Option<Vec<&'a str>>,
    /// True if the status category is done. `None` is unknown.
    pub done: Option<bool>,
    /// The issue type's hierarchy level. `None` is unknown.
    pub level: Option<i64>,
}

/// The choice IDs that an issue has for one type. `None` means unknown.
fn values(kind: FilterKind, facts: &Facts<'_>) -> Option<Vec<String>> {
    match kind {
        FilterKind::Status => Some(vec![facts.status.clone()]),
        FilterKind::Assignee => Some(
            facts
                .assignee
                .map(|id| format!("user:{id}"))
                .into_iter()
                .collect(),
        ),
        FilterKind::Label => Some(facts.labels.iter().map(|l| format!("label:{l}")).collect()),
        FilterKind::Version => facts
            .versions
            .as_ref()
            .map(|ids| ids.iter().map(|id| format!("version:{id}")).collect()),
        FilterKind::Epic => facts
            .epics
            .as_ref()
            .map(|ids| ids.iter().map(|id| format!("epic:{id}")).collect()),
        FilterKind::Progress => facts
            .done
            .map(|done| vec![(if done { DONE } else { OPEN }).to_owned()]),
        FilterKind::Level => facts.level.map(|level| vec![format!("level:{level}")]),
        FilterKind::Blocked => Some(
            [
                (facts.blocks.blocked, BLOCKED),
                (facts.blocks.blocking, BLOCKING),
                (facts.blocks.unknown, UNKNOWN),
            ]
            .into_iter()
            .filter(|&(has, _)| has)
            .map(|(_, id)| id.to_owned())
            .collect(),
        ),
    }
}

/// True if the issue has at least one of the chosen values. `none` is chosen only for a type whose
/// value is known to be empty.
fn matches_kind(kind: FilterKind, chosen: &[String], facts: &Facts<'_>) -> bool {
    let Some(have) = values(kind, facts) else {
        return false;
    };
    chosen.iter().any(|choice| {
        if choice == NONE {
            // These types have no "none": a saved `none` there matches nothing.
            !matches!(
                kind,
                FilterKind::Blocked | FilterKind::Progress | FilterKind::Level
            ) && have.is_empty()
        } else {
            have.iter().any(|value| value == choice)
        }
    })
}

/// True if the issue passes every type that has a choice.
pub fn matches(filters: &Filters, facts: &Facts<'_>) -> bool {
    ALL_KINDS.iter().all(|&kind| {
        let chosen = filters.chosen(kind);
        chosen.is_empty() || matches_kind(kind, chosen, facts)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts<'a>(
        status: &str,
        assignee: Option<&'a str>,
        labels: &'a [String],
        versions: Option<Vec<&'a str>>,
    ) -> Facts<'a> {
        Facts {
            status: status.to_owned(),
            assignee,
            labels,
            versions,
            epics: None,
            blocks: Flags::default(),
            done: None,
            level: None,
        }
    }

    fn one(kind: FilterKind, ids: &[&str]) -> Filters {
        let ids: Vec<String> = ids.iter().map(|s| (*s).to_owned()).collect();
        let mut filters = Filters::default();
        match kind {
            FilterKind::Status => filters.statuses = ids,
            FilterKind::Assignee => filters.assignees = ids,
            FilterKind::Label => filters.labels = ids,
            FilterKind::Version => filters.versions = ids,
            FilterKind::Epic => filters.epics = ids,
            FilterKind::Blocked => filters.blocked = ids,
            FilterKind::Progress => filters.progress = ids,
            FilterKind::Level => filters.levels = ids,
        }
        filters
    }

    #[test]
    fn no_choice_matches_everything_and_is_not_active() {
        let none: [String; 0] = [];
        assert!(!Filters::default().is_active());
        assert!(matches(&Filters::default(), &facts("s", None, &none, None)));
    }

    #[test]
    fn choices_of_one_type_are_or_and_different_types_are_and() {
        let labels = ["a".to_owned(), "b".to_owned()];
        let f = facts("status:new:To Do", Some("u1"), &labels, Some(vec!["7"]));
        assert!(matches(
            &one(FilterKind::Label, &["label:a", "label:z"]),
            &f
        ));
        assert!(!matches(
            &one(FilterKind::Label, &["label:y", "label:z"]),
            &f
        ));
        let mut both = one(FilterKind::Label, &["label:a"]);
        both.assignees = vec!["user:u2".to_owned()];
        assert!(!matches(&both, &f), "AND: the assignee does not match");
        both.assignees = vec!["user:u2".to_owned(), "user:u1".to_owned()];
        assert!(matches(&both, &f));
    }

    #[test]
    fn none_matches_only_a_known_empty_value() {
        let no_labels: [String; 0] = [];
        let known_empty = facts("s", None, &no_labels, Some(vec![]));
        let unknown = facts("s", None, &no_labels, None);
        assert!(matches(&one(FilterKind::Assignee, &[NONE]), &known_empty));
        assert!(matches(&one(FilterKind::Label, &[NONE]), &known_empty));
        assert!(matches(&one(FilterKind::Version, &[NONE]), &known_empty));
        assert!(
            !matches(&one(FilterKind::Version, &[NONE]), &unknown),
            "versions that were never synced are not \"No version\""
        );
        assert!(!matches(
            &one(FilterKind::Version, &["version:7"]),
            &unknown
        ));
        // `none` next to a real choice is an OR.
        assert!(matches(
            &one(FilterKind::Version, &[NONE, "version:7"]),
            &facts("s", None, &no_labels, Some(vec!["7"]))
        ));
    }

    #[test]
    fn a_choice_that_no_issue_has_matches_nothing() {
        let labels = ["a".to_owned()];
        let f = facts("s", Some("u1"), &labels, Some(vec!["7"]));
        for filters in [
            one(FilterKind::Status, &["status:done:Gone"]),
            one(FilterKind::Assignee, &["user:nobody"]),
            one(FilterKind::Label, &["gone"]),
            one(FilterKind::Version, &["7"]), // no prefix: not an ID of ours
        ] {
            assert!(!matches(&filters, &f));
        }
    }

    #[test]
    fn the_epic_type_matches_the_epics_above_an_issue_and_none_only_when_known() {
        let no_labels: [String; 0] = [];
        let mut under = facts("s", None, &no_labels, None);
        under.epics = Some(vec!["10", "20"]);
        let mut alone = facts("s", None, &no_labels, None);
        alone.epics = Some(vec![]);
        let unknown = facts("s", None, &no_labels, None);
        assert!(matches(&one(FilterKind::Epic, &["epic:20"]), &under));
        assert!(!matches(&one(FilterKind::Epic, &["epic:30"]), &under));
        assert!(!matches(&one(FilterKind::Epic, &[NONE]), &under));
        assert!(matches(&one(FilterKind::Epic, &[NONE]), &alone));
        assert!(!matches(&one(FilterKind::Epic, &[NONE]), &unknown));
        assert!(!matches(&one(FilterKind::Epic, &["epic:10"]), &unknown));
        assert!(one(FilterKind::Epic, &["epic:10"]).is_active());
    }

    #[test]
    fn the_blocked_type_reads_the_flags_with_or_inside_and_has_no_none() {
        let no_labels: [String; 0] = [];
        let mut f = facts("s", None, &no_labels, Some(vec![]));
        assert!(!matches(&one(FilterKind::Blocked, &[BLOCKED]), &f));
        f.blocks = Flags {
            blocked: true,
            blocking: true,
            unknown: false,
        };
        assert!(matches(&one(FilterKind::Blocked, &[BLOCKED]), &f));
        assert!(matches(&one(FilterKind::Blocked, &[BLOCKING]), &f));
        assert!(!matches(&one(FilterKind::Blocked, &[UNKNOWN]), &f));
        assert!(
            matches(&one(FilterKind::Blocked, &[UNKNOWN, BLOCKING]), &f),
            "OR"
        );
        let mut both = one(FilterKind::Blocked, &[BLOCKED]);
        both.labels = vec!["label:a".to_owned()];
        assert!(!matches(&both, &f), "AND: the label does not match");
        // No "none": it matches nothing, also for an issue with no marker.
        let clear = facts("s", None, &no_labels, Some(vec![]));
        assert!(!matches(&one(FilterKind::Blocked, &[NONE]), &clear));
        assert!(!matches(&one(FilterKind::Blocked, &[NONE]), &f));
        assert!(!matches(&one(FilterKind::Blocked, &["blocked:other"]), &f));
    }

    #[test]
    fn progress_and_level_read_the_category_and_the_level_and_unknown_matches_nothing() {
        let no_labels: [String; 0] = [];
        let mut epic = facts("s", None, &no_labels, None);
        epic.done = Some(false);
        epic.level = Some(1);
        let mut story = facts("s", None, &no_labels, None);
        story.done = Some(true);
        story.level = Some(0);
        let unknown = facts("s", None, &no_labels, None);
        assert!(matches(&one(FilterKind::Progress, &[OPEN]), &epic));
        assert!(!matches(&one(FilterKind::Progress, &[OPEN]), &story));
        assert!(matches(&one(FilterKind::Progress, &[DONE]), &story));
        assert!(!matches(
            &one(FilterKind::Progress, &[OPEN, DONE]),
            &unknown
        ));
        assert!(!matches(&one(FilterKind::Progress, &[NONE]), &unknown));
        assert!(matches(&one(FilterKind::Level, &["level:1"]), &epic));
        assert!(!matches(&one(FilterKind::Level, &["level:1"]), &story));
        assert!(matches(
            &one(FilterKind::Level, &["level:1", "level:0"]),
            &story
        ));
        assert!(!matches(&one(FilterKind::Level, &["level:0"]), &unknown));
        assert!(!matches(&one(FilterKind::Level, &[NONE]), &unknown));
        let mut both = one(FilterKind::Progress, &[OPEN]);
        both.levels = vec!["level:1".to_owned()];
        assert!(matches(&both, &epic));
        assert!(!matches(&both, &story), "AND");
    }
}
