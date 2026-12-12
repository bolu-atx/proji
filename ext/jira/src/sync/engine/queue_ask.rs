//! What Jira shows right before a queued change is sent (story 8.10). A queued change waited, so it
//! goes out only if Jira still shows what the person saw when they chose it. Reads only.
//!
//! Jira can still change between this read and the request. Nothing can rule that out.

use super::Engine;
use crate::api::{ApiError, Client};
use crate::pending::{ChangeKind, StatusChange, Words};
use crate::writes::{AllowedChange, CurrentValues};
use crate::writes_view::say;

/// The answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    /// Jira shows what the change was based on.
    Same,
    /// The connection did not work, or Jira asked to wait. The change can wait.
    Later,
    /// The change must not be sent.
    No(Words),
}

/// True for a problem that can pass without a person: no connection, or Jira asks to wait.
pub(super) fn passes(error: ApiError) -> bool {
    matches!(
        error,
        ApiError::Network
            | ApiError::Timeout
            | ApiError::RateLimited { .. }
            | ApiError::Held
            | ApiError::Status(429)
    )
}

/// Whether a value is still the one that the change was based on. `wanted` is what it asks for.
fn compare<T: PartialEq>(now: &T, based_on: &T, wanted: &T) -> Asked {
    if now == wanted {
        Asked::No(say::nothing_to_change())
    } else if now == based_on {
        Asked::Same
    } else {
        Asked::No(say::value_changed())
    }
}

/// The check of a status change: the old status, and the chosen change as Jira allows it now.
fn status(change: &StatusChange, current: &CurrentValues, allowed: &[AllowedChange]) -> Asked {
    let same = compare(&current.status_id, &change.from_status, &change.to_status);
    if same != Asked::Same {
        return same;
    }
    let still = allowed.iter().any(|one| {
        one.id == change.transition_id
            && one.to_id == change.to_status
            && one.available
            && !one.needs_fields
    });
    if still {
        Asked::Same
    } else {
        Asked::No(say::open_in_jira())
    }
}

impl Engine {
    /// Reads what a queued change was based on. A failed read never counts as "the same".
    /// A 401 counts only for `generation`, the settings that the change began under.
    pub(super) async fn queue_ask(
        &self,
        client: &Client,
        kind: &ChangeKind,
        generation: u64,
    ) -> Asked {
        let failed = |error: ApiError| {
            self.read_failed_at(error, generation);
            if passes(error) {
                Asked::Later
            } else {
                Asked::No(say::old_unknown())
            }
        };
        match kind {
            ChangeKind::Status(change) => {
                let allowed = match client.allowed_transitions(&change.issue_id).await {
                    Ok(allowed) => allowed,
                    Err(error) => return failed(error),
                };
                match client.issue_current(&change.issue_id).await {
                    Ok(current) => status(change, &current, &allowed),
                    Err(error) => failed(error),
                }
            }
            ChangeKind::Assignee(change) => match client.issue_current(&change.issue_id).await {
                Ok(current) => compare(&current.assignee, &change.from, &change.to),
                Err(error) => failed(error),
            },
            ChangeKind::Label(change) => match client.issue_labels(&change.issue_id).await {
                Ok(labels) => compare(&labels.contains(&change.label), &!change.add, &change.add),
                Err(error) => failed(error),
            },
            ChangeKind::Parent(change) => match client.issue_parent(&change.issue_id).await {
                Ok(parent) => compare(&parent, &change.from, &change.to),
                Err(error) => failed(error),
            },
            // Not queued yet (story 8.10, steps 2 and 3).
            ChangeKind::Comment(_) | ChangeKind::Move(_) => {
                Asked::No(crate::pending::words::bad_input())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change() -> StatusChange {
        StatusChange {
            issue_id: "10".to_owned(),
            transition_id: "21".to_owned(),
            from_status: "1".to_owned(),
            to_status: "2".to_owned(),
        }
    }

    fn shows(status_id: &str) -> CurrentValues {
        CurrentValues {
            status_id: status_id.to_owned(),
            status_name: None,
            assignee: None,
        }
    }

    fn allowed() -> AllowedChange {
        AllowedChange {
            id: "21".to_owned(),
            name: "Finish".to_owned(),
            to_id: "2".to_owned(),
            to_name: "Done".to_owned(),
            to_category: None,
            available: true,
            has_screen: false,
            needs_fields: false,
        }
    }

    #[test]
    fn a_status_goes_out_only_from_the_status_that_was_seen() {
        let list = [allowed()];
        assert_eq!(status(&change(), &shows("1"), &list), Asked::Same);
        assert_eq!(
            status(&change(), &shows("3"), &list),
            Asked::No(say::value_changed())
        );
        assert_eq!(
            status(&change(), &shows("2"), &list),
            Asked::No(say::nothing_to_change())
        );
    }

    #[test]
    fn a_status_change_must_still_be_allowed_as_it_was_chosen() {
        let refused = Asked::No(say::open_in_jira());
        let with = |edit: fn(&mut AllowedChange)| {
            let mut one = allowed();
            edit(&mut one);
            status(&change(), &shows("1"), &[one])
        };
        assert_eq!(status(&change(), &shows("1"), &[]), refused);
        assert_eq!(with(|one| one.id = "22".to_owned()), refused);
        // The same change now leads to another status.
        assert_eq!(with(|one| one.to_id = "9".to_owned()), refused);
        assert_eq!(with(|one| one.available = false), refused);
        assert_eq!(with(|one| one.needs_fields = true), refused);
    }

    #[test]
    fn only_a_connection_problem_or_a_wait_lets_a_change_wait() {
        let wait = std::time::Duration::from_secs(1);
        for error in [
            ApiError::Network,
            ApiError::Timeout,
            ApiError::Held,
            ApiError::Status(429),
            ApiError::RateLimited { wait },
        ] {
            assert!(passes(error), "{error:?}");
        }
        for error in [
            ApiError::Unauthorized,
            ApiError::Forbidden,
            ApiError::NotFound,
            ApiError::BadReply,
            ApiError::Status(500),
        ] {
            assert!(!passes(error), "{error:?}");
        }
    }
}
