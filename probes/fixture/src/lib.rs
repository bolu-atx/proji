//! Fake Jira issues for tests and probes.
//!
//! [`generate`] builds the same issues for the same seed. The issues have parents, several
//! projects and statuses, and some long titles. Issue IDs are numeric strings. They are separate
//! from issue keys such as `APP-120`.
//!
//! This crate has no NSH dependency, so any probe can use it.

mod rng;
mod titles;

use rng::Rng;

/// How many issues [`generate`] makes.
pub const ISSUE_COUNT: usize = 5_000;

/// How many children the largest parent has. No other parent has this many.
pub const LARGEST_PARENT_CHILDREN: usize = 500;

/// The deepest level: 0 is an epic, 4 is the deepest issue. A tree has 5 levels.
pub const DEEPEST_LEVEL: u8 = 4;

/// The projects, as keys.
pub const PROJECTS: &[&str] = &["APP", "OPS", "WEB", "DATA", "MOB"];

/// The statuses, with each one's category.
pub const STATUSES: &[(&str, StatusCategory)] = &[
    ("To Do", StatusCategory::ToDo),
    ("In Progress", StatusCategory::InProgress),
    ("In Review", StatusCategory::InProgress),
    ("Blocked", StatusCategory::InProgress),
    ("Done", StatusCategory::Done),
];

/// How often each status in [`STATUSES`] is used, as weights.
const STATUS_WEIGHTS: [usize; 5] = [30, 20, 10, 5, 35];

/// The first issues are epics. Their number is 4 for each project.
const EPICS: usize = 4 * PROJECTS.len();

/// Jira's three status categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusCategory {
    /// Work that has not started.
    ToDo,
    /// Work that is under way.
    InProgress,
    /// Finished work.
    Done,
}

impl StatusCategory {
    /// A short name for the category: `todo`, `progress` or `done`.
    pub fn name(self) -> &'static str {
        match self {
            Self::ToDo => "todo",
            Self::InProgress => "progress",
            Self::Done => "done",
        }
    }
}

/// One fake issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// A numeric string that never changes, such as `10042`.
    pub id: String,
    /// The key, such as `APP-120`. It is not the ID.
    pub key: String,
    /// The project's key.
    pub project: String,
    /// The ID of the parent, if there is one. A parent always comes before its children.
    pub parent_id: Option<String>,
    /// How deep the issue is: 0 for an epic or an issue with no parent.
    pub level: u8,
    /// The issue type's name, from the level.
    pub issue_type: String,
    /// The status's name.
    pub status: String,
    /// The status's category.
    pub status_category: StatusCategory,
    /// The title. Some are long.
    pub title: String,
}

const TYPES: &[&str] = &["Epic", "Story", "Task", "Subtask", "Sub-subtask"];

/// Builds the issues for tests and probes. The same seed always gives the same issues, in the
/// same order. Parents come before their children, and the order is not the order of a tree.
///
/// The issues are:
/// - [`ISSUE_COUNT`] in total, in the projects in [`PROJECTS`]
/// - 20 epics, one of them with exactly [`LARGEST_PARENT_CHILDREN`] children
/// - some issues with no parent, and levels down to [`DEEPEST_LEVEL`]
pub fn generate(seed: u64) -> Vec<Issue> {
    let mut build = Build {
        rng: Rng::new(seed),
        issues: Vec::with_capacity(ISSUE_COUNT),
        next: vec![100; PROJECTS.len()],
    };
    // 4 epics for each project. The first one is the largest parent.
    let mut epics = Vec::new();
    for _ in 0..4 {
        for project in 0..PROJECTS.len() {
            epics.push(build.add(project, None));
        }
    }
    for _ in 0..LARGEST_PARENT_CHILDREN {
        build.add(0, Some(epics[0]));
    }
    for epic in epics.iter().skip(1) {
        let project = PROJECTS
            .iter()
            .position(|p| *p == build.issues[*epic].project)
            .unwrap_or(0);
        for _ in 0..build.rng.between(12, 24) {
            build.add(project, Some(*epic));
        }
    }
    // Stories with no epic.
    for _ in 0..120 {
        let project = build.rng.below(PROJECTS.len());
        build.add(project, None);
    }
    // The rest are tasks and subtasks under stories, tasks and subtasks. Never under an epic, so
    // that the largest parent stays at 500 children.
    while build.issues.len() < ISSUE_COUNT {
        let parent = build.rng.below(build.issues.len());
        if parent < EPICS || build.issues[parent].level >= DEEPEST_LEVEL {
            continue;
        }
        let project = PROJECTS
            .iter()
            .position(|p| *p == build.issues[parent].project)
            .unwrap_or(0);
        build.add(project, Some(parent));
    }
    build.issues
}

struct Build {
    rng: Rng,
    issues: Vec<Issue>,
    /// The next key number of each project.
    next: Vec<usize>,
}

impl Build {
    /// Adds an issue to `project` under `parent` (an index in `issues`), and returns its index.
    fn add(&mut self, project: usize, parent: Option<usize>) -> usize {
        let index = self.issues.len();
        let number = self.next[project];
        self.next[project] += 1;
        let level = parent.map_or(0, |p| self.issues[p].level + 1);
        let (status, status_category) = STATUSES[self.rng.weighted(&STATUS_WEIGHTS)];
        let issue_type = if parent.is_none() && index >= EPICS {
            "Story"
        } else {
            TYPES[level as usize]
        };
        self.issues.push(Issue {
            id: (10_000 + index).to_string(),
            key: format!("{}-{number}", PROJECTS[project]),
            project: PROJECTS[project].to_owned(),
            parent_id: parent.map(|p| self.issues[p].id.clone()),
            level,
            issue_type: issue_type.to_owned(),
            status: status.to_owned(),
            status_category,
            title: titles::title(&mut self.rng),
        });
        index
    }
}

/// Makes exactly 100 repeatable replacements, preserving IDs and parents. The first 32
/// include the largest parent and its first children; the rest rotate through the fixture.
/// A round is an absolute replacement, so applying it twice is idempotent.
pub fn updates(seed: u64, round: u32) -> Vec<Issue> {
    let all = generate(seed);
    let mut indices: Vec<usize> = (0..32).collect();
    let start = 32 + ((seed as usize + round as usize * 97) % (ISSUE_COUNT - 32));
    for offset in 0..68 {
        indices.push(32 + (start - 32 + offset) % (ISSUE_COUNT - 32));
    }
    indices
        .into_iter()
        .map(|index| {
            let mut issue = all[index].clone();
            let old = STATUSES
                .iter()
                .position(|(s, _)| *s == issue.status)
                .unwrap();
            let (status, category) = STATUSES[(old + 1 + round as usize % 4) % STATUSES.len()];
            issue.status = status.to_owned();
            issue.status_category = category;
            issue.title = format!("Update {round}: {}", issue.title);
            issue
        })
        .collect()
}
