//! Reads the changes for TSX (stories 8.1 to 8.3): the changes of one issue, or every open one.
//! No network. A file that cannot be used gives words, and reading issues still works.

use std::sync::Arc;

use super::Engine;
use super::writes::on_outbox;
use crate::pending::moves::change_text;
use crate::pending::{ChangeField, ChangeKind, PendingChange, PendingState, is_open};
use crate::store::outbox::Row;
use crate::writes_view::{
    ChangeInfo, ChangesRead, FieldView, MessageView, StateView, say, state_text, state_view,
};

fn field_view(field: ChangeField) -> FieldView {
    match field {
        ChangeField::Status => FieldView::Status,
        ChangeField::Assignee => FieldView::Assignee,
        ChangeField::Comment => FieldView::Comment,
        ChangeField::Move => FieldView::Move,
        ChangeField::Labels => FieldView::Labels,
        ChangeField::Parent => FieldView::Parent,
    }
}

/// True if the change is for this issue. A move is for every issue that it holds.
fn involves(change: &PendingChange, issue: &str) -> bool {
    match change.kind() {
        ChangeKind::Move(moved) => moved.issues.iter().any(|id| id == issue),
        _ => change.issue_id() == issue,
    }
}

/// One row, ready to draw.
pub fn info_of(row: &Row) -> ChangeInfo {
    let state = state_view(row.change.state());
    let shown_text = match row.change.kind() {
        ChangeKind::Status(_) => row.extra.to_name.clone(),
        ChangeKind::Assignee(change) => Some(row.extra.to_name.clone().unwrap_or_else(|| {
            if change.to.is_some() {
                "Another person".to_owned()
            } else {
                "Unassigned".to_owned()
            }
        })),
        ChangeKind::Comment(_) => None,
        ChangeKind::Move(_) => Some(change_text(&row.change)),
        ChangeKind::Label(change) => {
            let verb = if change.add { "Add" } else { "Remove" };
            Some(format!("{verb} {}", change.label))
        }
        ChangeKind::Parent(change) => Some(match (&change.to, &row.extra.to_name) {
            (None, _) => "No parent".to_owned(),
            (Some(_), Some(key)) => format!("Parent {key}"),
            (Some(_), None) => "Another parent".to_owned(),
        }),
    };
    let unclear = row.change.state() == PendingState::Unclear;
    let message = row
        .message
        .as_ref()
        .filter(|_| !row.dismissed)
        .map(MessageView::from);
    ChangeInfo {
        local_id: row.change.local_id().to_owned(),
        issue_id: row.change.issue_id().to_owned(),
        field: field_view(row.change.field()),
        state,
        state_text: state_text(state).to_owned(),
        screen_name: format!(
            "{}. {}",
            state_text(state),
            shown_text.clone().unwrap_or_default()
        ),
        shown_text,
        message,
        can_check: unclear,
        can_close: unclear,
        can_cancel: row.change.state() == PendingState::Queued,
    }
}

impl Engine {
    /// The changes of one issue (`Some`), or every open change (`None`). For an issue it also lists
    /// the changes whose message was not dismissed, and the saved rows that cannot be read.
    pub async fn read_changes(self: &Arc<Self>, issue_id: Option<String>) -> ChangesRead {
        let problem = |text: String| ChangesRead {
            issue_id: issue_id.clone(),
            changes: Vec::new(),
            problem: Some(text),
        };
        let scope = match self.scope().await {
            Ok(scope) => scope,
            // Drafts and changes need a saved account: with none, there are no changes either.
            Err(words) if words.title == say::no_account().title => {
                return ChangesRead {
                    issue_id,
                    changes: Vec::new(),
                    problem: None,
                };
            }
            Err(words) => return problem(format!("{}. {}", words.title, words.what_to_do)),
        };
        let (site, account) = (scope.site, scope.account);
        let Ok(loaded) = on_outbox(&scope.outbox, move |outbox| outbox.load(&site, &account)).await
        else {
            let words = say::read_failed();
            return problem(format!("{}. {}", words.title, words.what_to_do));
        };
        let mut changes: Vec<ChangeInfo> = loaded
            .rows
            .iter()
            .filter(|row| match &issue_id {
                Some(issue) => {
                    involves(&row.change, issue)
                        && (row.change.is_open() || (row.message.is_some() && !row.dismissed))
                }
                None => row.change.parts().iter().any(|p| is_open(p.state)),
            })
            .map(info_of)
            .collect();
        for lost in &loaded.unreadable {
            if issue_id
                .as_ref()
                .is_none_or(|issue| *issue == lost.issue_id)
            {
                changes.push(ChangeInfo {
                    local_id: lost.local_id.clone(),
                    issue_id: lost.issue_id.clone(),
                    field: match lost.field.as_str() {
                        "assignee" => FieldView::Assignee,
                        "comment" => FieldView::Comment,
                        "move" => FieldView::Move,
                        "labels" => FieldView::Labels,
                        "parent" => FieldView::Parent,
                        _ => FieldView::Status,
                    },
                    state: StateView::Unreadable,
                    state_text: state_text(StateView::Unreadable).to_owned(),
                    screen_name: state_text(StateView::Unreadable).to_owned(),
                    shown_text: None,
                    message: None,
                    can_check: false,
                    can_close: false,
                    can_cancel: false,
                });
            }
        }
        ChangesRead {
            issue_id,
            changes,
            problem: None,
        }
    }
}
