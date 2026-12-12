//! The parent of one issue (story 8.12): `PUT /rest/api/3/issue/{id}`.
//!
//! The spec of Edit issue (read 2026-12-12) says: "The parent field may be set by key or ID. For
//! standard issue types, the parent may be removed by setting `update.parent.set.none` to *true*."
//! So a set sends `{"fields":{"parent":{"id":".."}}}` and a clear sends
//! `{"update":{"parent":[{"set":{"none":true}}]}}`. Neither body has been tried on a real site
//! (docs/relationships.md). Done on 204; rejected on 400, 401, 403 or 404, as for one label. Every
//! other answer is `Unclear`, so a read decides.

use reqwest::Method;
use serde_json::{Value, json};

use super::{gate, once, rejected};
use crate::writes::WriteClient;
use crate::writes::ids::is_issue_id;
use crate::writes::outcome::{WriteResult, unclear_redirect, unclear_status};

/// The body that sets the parent to `to`, or clears it for `None`.
pub fn parent_body(to: Option<&str>) -> Value {
    match to {
        Some(id) => json!({"fields": {"parent": {"id": id}}}),
        None => json!({"update": {"parent": [{"set": {"none": true}}]}}),
    }
}

impl WriteClient {
    /// Sets the parent of one issue by ID, or clears it with `None`. Both must be issue IDs, never
    /// keys, and an issue is never its own parent: those are refused before anything is sent.
    pub async fn change_parent(&self, issue_id: &str, to: Option<&str>) -> WriteResult {
        if let Some(no) = gate(self) {
            return no;
        }
        if !is_issue_id(issue_id) || to.is_some_and(|id| !is_issue_id(id) || id == issue_id) {
            return WriteResult::not_sent(
                "Bad issue ID",
                "The issue and its parent must be two IDs: digits only, never a key.",
            );
        }
        let body = parent_body(to);
        let reply = match once(
            self,
            Method::PUT,
            &format!("/rest/api/3/issue/{issue_id}"),
            Some(&body),
        )
        .await
        {
            Ok(reply) => reply,
            Err(result) => return result,
        };
        match reply.status {
            204 => WriteResult::done("Parent changed", "The issue is under its new parent."),
            status if rejected(status, &[400, 401, 403, 404]) => WriteResult::rejected_by(
                status,
                "Jira refused the new parent",
                "Jira clearly said no before changing anything. The parent may be at the wrong level or in another project, or the site may still use the Epic Link field.",
            ),
            status if (300..400).contains(&status) => unclear_redirect(),
            _ => unclear_status(reply.retry_after),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_names_the_parent_by_id_and_a_clear_sets_none() {
        assert_eq!(
            parent_body(Some("5000")).to_string(),
            r#"{"fields":{"parent":{"id":"5000"}}}"#
        );
        assert_eq!(
            parent_body(None).to_string(),
            r#"{"update":{"parent":[{"set":{"none":true}}]}}"#
        );
    }
}
