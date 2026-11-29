//! Small named datasets for shared headless state tests; the UI never sends issue arrays.
use proji_fixture::{Issue, StatusCategory};
pub(crate) fn issues(name: &str) -> Vec<Issue> {
    if name == "empty" || name == "error" {
        return vec![];
    }
    if name != "tiny" {
        return proji_fixture::generate(1);
    }
    [
        (
            "1",
            "APP-1",
            None,
            0,
            "Epic",
            "To Do",
            StatusCategory::ToDo,
            "Epic one",
        ),
        (
            "2",
            "APP-2",
            Some("1"),
            1,
            "Story",
            "In Progress",
            StatusCategory::InProgress,
            "Story under one",
        ),
        (
            "3",
            "APP-3",
            Some("1"),
            1,
            "Story",
            "Done",
            StatusCategory::Done,
            "Another story under one",
        ),
        (
            "4",
            "APP-4",
            Some("2"),
            2,
            "Task",
            "To Do",
            StatusCategory::ToDo,
            "Task under two",
        ),
        (
            "5",
            "OPS-1",
            None,
            0,
            "Story",
            "Done",
            StatusCategory::Done,
            "A story with no parent",
        ),
    ]
    .into_iter()
    .map(
        |(id, key, parent, level, kind, status, category, title)| Issue {
            id: id.into(),
            key: key.into(),
            project: key.split('-').next().unwrap().into(),
            parent_id: parent.map(str::to_owned),
            level,
            issue_type: kind.into(),
            status: status.into(),
            status_category: category,
            title: title.into(),
        },
    )
    .collect()
}
