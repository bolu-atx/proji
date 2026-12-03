//! The fake's dev-status routes (story 4.6): the summary and the pull request detail of Jira's development panel, in the
//! shape a real site gave on 2026-12-03 (#125). `State::pull_requests` holds the pull requests of each issue ID, as Jira's
//! `pullRequests` entries; an issue that is not there has none.
use serde_json::{Value, json};

use super::Reply;
use super::fake_jira::State;

/// The one source the GitHub for Jira app reports under.
pub const SOURCE: &str = "oAuth-com.github.integration.production";

/// True for a dev-status path.
pub fn is_path(path: &str) -> bool {
    path.starts_with("/rest/dev-status/latest/issue/")
}

fn query(full_path: &str, name: &str) -> Option<String> {
    full_path.split_once('?')?.1.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| value.to_owned())
    })
}

/// `summary?issueId=` and `detail?issueId=&applicationType=&dataType=pullrequest`. The detail answers 500 with no
/// `applicationType` and an empty list for any other source, as the real site does.
pub fn reply(state: &mut State, full_path: &str) -> Reply {
    state.devstatus_requests.push(full_path.to_owned());
    let path = full_path.split('?').next().unwrap_or("");
    let Some(id) = query(full_path, "issueId") else {
        return Reply::json(400, "{}");
    };
    let pulls = state.pull_requests.get(&id).cloned().unwrap_or_default();
    match &path["/rest/dev-status/latest/issue/".len()..] {
        "summary" => {
            let by = if pulls.is_empty() {
                json!({})
            } else {
                json!({ SOURCE: { "count": pulls.len(), "name": "GitHub" } })
            };
            let summary = json!({ "errors": [], "configErrors": [], "summary": {
                "pullrequest": { "overall": { "count": pulls.len(), "lastUpdated": null, "stateCount": pulls.len(), "state": "OPEN", "open": true, "dataType": "pullrequest" }, "byInstanceType": by },
                "branch": { "overall": { "count": 0 }, "byInstanceType": {} } } });
            Reply::ok(&summary.to_string())
        }
        "detail" => match query(full_path, "applicationType") {
            None => Reply::json(500, "{}"),
            Some(source)
                if source == SOURCE
                    && query(full_path, "dataType").as_deref() == Some("pullrequest") =>
            {
                let detail = json!({ "errors": [], "detail": [{ "branches": [], "pullRequests": pulls, "repositories": [], "_instance": { "type": SOURCE, "typeName": "GitHub" } }] });
                Reply::ok(&detail.to_string())
            }
            Some(_) => Reply::ok(r#"{"errors":[],"detail":[]}"#),
        },
        _ => Reply::json(404, "{}"),
    }
}

/// A pull request entry as Jira gives it.
pub fn pull(number: u32, status: &str, updated: &str) -> Value {
    json!({
        "id": format!("#{number}"), "name": format!("Change {number}"), "status": status,
        "url": format!("https://github.com/example/app/pull/{number}"), "lastUpdate": updated,
        "repositoryName": "example/app", "repositoryUrl": "https://github.com/example/app",
        "author": { "name": "A Person", "avatar": "https://example.com/a.png" }, "reviewers": [], "commentCount": 0,
        "source": { "branch": format!("APP-{number}-change"), "url": "https://github.com/example/app/tree/x" },
        "destination": { "branch": "main", "url": "https://github.com/example/app/tree/main" }
    })
}
