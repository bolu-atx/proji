//! Writes a change to JSON and reads it back. A comment body is the ADF of the draft, never the raw
//! text. Reading is strict: anything unknown gives `None`, and the row is then kept but never sent
//! (`PendingChange::restore` checks the rest).

use serde_json::{Value, json};

use crate::pending::{
    AssigneeChange, ChangeKind, CommentChange, LabelChange, MoveAnchor, MoveChange, ParentChange,
    Part, PendingState, StatusChange,
};

/// The name of a state in the file. `Partial` is never a state of a part.
pub fn state_name(state: PendingState) -> &'static str {
    match state {
        PendingState::Queued => "queued",
        PendingState::Saved => "saved",
        PendingState::Sending => "sending",
        PendingState::Unclear => "unclear",
        PendingState::Done => "done",
        PendingState::Rejected => "rejected",
        PendingState::NotSent => "not_sent",
        PendingState::NotMade => "not_made",
        PendingState::ClosedUnknown => "closed_unknown",
        PendingState::Partial => "partial",
    }
}

fn state_of(name: &str) -> Option<PendingState> {
    Some(match name {
        "queued" => PendingState::Queued,
        "saved" => PendingState::Saved,
        "sending" => PendingState::Sending,
        "unclear" => PendingState::Unclear,
        "done" => PendingState::Done,
        "rejected" => PendingState::Rejected,
        "not_sent" => PendingState::NotSent,
        "not_made" => PendingState::NotMade,
        "closed_unknown" => PendingState::ClosedUnknown,
        _ => return None,
    })
}

/// The name of a field in the `field` column.
pub fn field_name(kind: &ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Status(_) => "status",
        ChangeKind::Assignee(_) => "assignee",
        ChangeKind::Comment(_) => "comment",
        ChangeKind::Move(_) => "move",
        ChangeKind::Label(_) => "labels",
        ChangeKind::Parent(_) => "parent",
    }
}

/// The JSON text of a change's details.
pub fn kind_to_json(kind: &ChangeKind) -> String {
    let value = match kind {
        ChangeKind::Status(s) => json!({"t": "status", "issue": s.issue_id,
            "transition": s.transition_id, "from": s.from_status, "to": s.to_status}),
        ChangeKind::Assignee(a) => json!({"t": "assignee", "issue": a.issue_id,
            "from": a.from, "to": a.to}),
        ChangeKind::Comment(c) => json!({"t": "comment", "issue": c.issue_id,
            "draft": c.draft_id, "body": c.body, "known": c.known_ids}),
        ChangeKind::Move(m) => json!({"t": "move", "board": m.board, "issues": m.issues,
            "from": m.from_place,
            "to": m.to_place, "before": m.anchor.before, "after": m.anchor.after}),
        ChangeKind::Label(l) => json!({"t": "labels", "issue": l.issue_id,
            "label": l.label, "add": l.add}),
        ChangeKind::Parent(p) => json!({"t": "parent", "issue": p.issue_id,
            "from": p.from, "to": p.to}),
    };
    value.to_string()
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

fn maybe(value: &Value, key: &str) -> Option<Option<String>> {
    match value.get(key)? {
        Value::Null => Some(None),
        Value::String(s) => Some(Some(s.clone())),
        _ => None,
    }
}

fn list(value: &Value, key: &str) -> Option<Vec<String>> {
    value
        .get(key)?
        .as_array()?
        .iter()
        .map(|item| item.as_str().map(str::to_owned))
        .collect()
}

/// Reads the details back, or `None` if the text is not a change that this code wrote.
pub fn kind_from_json(source: &str) -> Option<ChangeKind> {
    let value: Value = serde_json::from_str(source).ok()?;
    Some(match value.get("t")?.as_str()? {
        "status" => ChangeKind::Status(StatusChange {
            issue_id: text(&value, "issue")?,
            transition_id: text(&value, "transition")?,
            from_status: text(&value, "from")?,
            to_status: text(&value, "to")?,
        }),
        "assignee" => ChangeKind::Assignee(AssigneeChange {
            issue_id: text(&value, "issue")?,
            from: maybe(&value, "from")?,
            to: maybe(&value, "to")?,
        }),
        "comment" => ChangeKind::Comment(CommentChange {
            issue_id: text(&value, "issue")?,
            draft_id: text(&value, "draft")?,
            body: value.get("body")?.clone(),
            known_ids: match value.get("known")? {
                Value::Null => None,
                _ => Some(list(&value, "known")?),
            },
        }),
        "move" => ChangeKind::Move(MoveChange {
            board: text(&value, "board")?,
            issues: list(&value, "issues")?,
            from_place: list(&value, "from")?,
            to_place: text(&value, "to")?,
            anchor: MoveAnchor {
                before: maybe(&value, "before")?,
                after: maybe(&value, "after")?,
            },
        }),
        "labels" => ChangeKind::Label(LabelChange {
            issue_id: text(&value, "issue")?,
            label: text(&value, "label")?,
            add: value.get("add")?.as_bool()?,
        }),
        "parent" => ChangeKind::Parent(ParentChange {
            issue_id: text(&value, "issue")?,
            from: maybe(&value, "from")?,
            to: maybe(&value, "to")?,
        }),
        _ => return None,
    })
}

/// The JSON text of the parts.
pub fn parts_to_json(parts: &[Part]) -> String {
    let items: Vec<Value> = parts
        .iter()
        .map(|p| json!({"s": state_name(p.state), "end": p.request_ended, "fresh": p.fresh_from}))
        .collect();
    Value::Array(items).to_string()
}

/// Reads the parts back, or `None`.
pub fn parts_from_json(source: &str) -> Option<Vec<Part>> {
    let value: Value = serde_json::from_str(source).ok()?;
    value
        .as_array()?
        .iter()
        .map(|item| {
            Some(Part {
                state: state_of(item.get("s")?.as_str()?)?,
                request_ended: match item.get("end")? {
                    Value::Null => None,
                    other => Some(other.as_i64()?),
                },
                fresh_from: match item.get("fresh")? {
                    Value::Null => None,
                    other => Some(other.as_i64()?),
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_survives_the_round_trip() {
        let kind = ChangeKind::Assignee(AssigneeChange {
            issue_id: "10001".to_owned(),
            from: None,
            to: Some("acc-1".to_owned()),
        });
        assert_eq!(kind_from_json(&kind_to_json(&kind)), Some(kind));
        let parts = vec![Part::saved()];
        assert_eq!(parts_from_json(&parts_to_json(&parts)), Some(parts));
        let moved = ChangeKind::Move(MoveChange {
            board: "3".to_owned(),
            issues: vec!["10".to_owned(), "11".to_owned()],
            from_place: vec!["backlog".to_owned(), "sprint-4".to_owned()],
            to_place: "sprint-5".to_owned(),
            anchor: MoveAnchor {
                before: Some("12".to_owned()),
                after: None,
            },
        });
        assert_eq!(kind_from_json(&kind_to_json(&moved)), Some(moved));
        let label = ChangeKind::Label(LabelChange {
            issue_id: "10001".to_owned(),
            label: "front-end".to_owned(),
            add: false,
        });
        assert_eq!(kind_from_json(&kind_to_json(&label)), Some(label));
        let parent = ChangeKind::Parent(ParentChange {
            issue_id: "10001".to_owned(),
            from: Some("5000".to_owned()),
            to: None,
        });
        assert_eq!(kind_from_json(&kind_to_json(&parent)), Some(parent));
        // No `to`: a clear is never guessed from a missing value.
        assert!(kind_from_json("{\"t\":\"parent\",\"issue\":\"1\",\"from\":null}").is_none());
        // No `add`: the direction is never guessed.
        assert!(kind_from_json("{\"t\":\"labels\",\"issue\":\"1\",\"label\":\"x\"}").is_none());
        // A move with no board (not written by this code) is not read: it is kept and never sent.
        assert!(
            kind_from_json(
                "{\"t\":\"move\",\"issues\":[\"1\"],\"from\":[\"backlog\"],\"to\":\"sprint-1\",\"before\":null,\"after\":null}"
            )
            .is_none()
        );
        assert!(kind_from_json("{\"t\":\"other\"}").is_none());
        assert!(parts_from_json("[{\"s\":\"partial\",\"end\":null,\"fresh\":null}]").is_none());
    }
}
