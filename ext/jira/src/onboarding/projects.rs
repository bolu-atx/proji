//! The projects that the account can see: `GET /rest/api/3/project/search`.
//!
//! Atlassian's public OpenAPI file (`dac-static.atlassian.com/cloud/jira/platform/swagger-v3.v3.json`)
//! describes "Get projects paginated": "Returns a paginated list of projects visible to the user."
//! It takes `startAt` (default 0), `maxResults` ("must be less than or equal to 100"), `orderBy`
//! (`key` is one of its fields) and `action` (`view`: projects that the user can browse), and
//! returns a `PageBeanProject`: `values`, `startAt`, `maxResults`, `total`, `isLast` and `nextPage`.
//!
//! Every page is read, 100 at a time, up to [`MAX_PAGES`] pages. If the last page is not reached,
//! the list says that it was cut off. A reply that is not understood is an error, never a short
//! list.

use serde_json::Value;

use crate::api::{ApiError, Client};
use crate::config::is_project_key;

/// Projects per page. The most that the endpoint takes.
pub const PAGE_SIZE: usize = 100;
/// The most pages that are read.
pub const MAX_PAGES: usize = 20;

/// One project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// The key.
    pub key: String,
    /// The name. It can be empty.
    pub name: String,
}

/// What was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// The projects, in the order of the key.
    pub projects: Vec<Project>,
    /// True if more pages were left when the limit was reached.
    pub truncated: bool,
    /// How many projects have a key that proji cannot use. They are left out.
    pub skipped: usize,
}

/// One page, read.
struct Page {
    projects: Vec<Project>,
    skipped: usize,
    count: usize,
    last: bool,
}

fn parse_page(reply: &Value) -> Result<Page, ApiError> {
    let values = reply
        .get("values")
        .and_then(Value::as_array)
        .ok_or(ApiError::BadReply)?;
    let last = reply
        .get("isLast")
        .and_then(Value::as_bool)
        .ok_or(ApiError::BadReply)?;
    let mut projects = Vec::new();
    let mut skipped = 0;
    for value in values {
        let key = value
            .get("key")
            .and_then(Value::as_str)
            .ok_or(ApiError::BadReply)?;
        if !is_project_key(key) {
            skipped += 1;
            continue;
        }
        let name = value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        projects.push(Project {
            key: key.to_owned(),
            name: name.to_owned(),
        });
    }
    Ok(Page {
        projects,
        skipped,
        count: values.len(),
        last,
    })
}

/// Reads the projects, page by page.
pub async fn list(client: &Client) -> Result<Listed, ApiError> {
    let mut listed = Listed {
        projects: Vec::new(),
        truncated: false,
        skipped: 0,
    };
    let mut start = 0;
    for _ in 0..MAX_PAGES {
        let path = format!(
            "/rest/api/3/project/search?startAt={start}&maxResults={PAGE_SIZE}&orderBy=key&action=view"
        );
        let page = parse_page(&client.get(&path).await?)?;
        for project in page.projects {
            if !listed.projects.iter().any(|seen| seen.key == project.key) {
                listed.projects.push(project);
            }
        }
        listed.skipped += page.skipped;
        if page.last {
            return Ok(listed);
        }
        // A page that is not the last and has nothing in it would repeat for ever.
        if page.count == 0 {
            return Err(ApiError::BadReply);
        }
        start += page.count;
    }
    listed.truncated = true;
    Ok(listed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_page_reads_keys_and_names_and_skips_keys_that_cannot_be_used() {
        let page = parse_page(&json!({
            "isLast": true,
            "values": [
                {"key": "APP", "name": "App"},
                {"key": "A-B", "name": "Odd"},
                {"key": "OPS"}
            ]
        }))
        .unwrap();
        assert_eq!(page.count, 3);
        assert_eq!(page.skipped, 1);
        assert_eq!(page.projects[1].name, "");
        assert!(page.last);
    }

    #[test]
    fn a_page_that_is_not_understood_is_an_error() {
        for reply in [
            json!({"values": []}),
            json!({"isLast": true}),
            json!({"isLast": "yes", "values": []}),
            json!({"isLast": true, "values": [{"name": "x"}]}),
            json!({"isLast": true, "values": [{"key": 5}]}),
        ] {
            assert!(parse_page(&reply).is_err(), "{reply}");
        }
    }
}
