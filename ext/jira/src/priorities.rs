//! The order of the site's priorities: `GET /rest/api/3/priority/search`.
//!
//! Jira sites name and order their own priorities, so proji never ranks by name or by ID. It saves
//! the position of each priority in the list that Jira sends.
//!
//! What the public OpenAPI file (`dac-static.atlassian.com/cloud/jira/platform/swagger-v3.v3.json`,
//! read on 2026-11-29) says:
//!
//! - `GET /rest/api/3/priority` ("Get priorities", the list of all priorities) is **deprecated**:
//!   "Use Search priorities instead".
//! - `GET /rest/api/3/priority/search` ("Search priorities") is **not** deprecated. It needs only
//!   "Permission to access Jira". It is paged (`startAt`, `maxResults`, and `isLast`, `total`,
//!   `values` in the reply). Its `onlyDefault` parameter and `isDefault` property are deprecated:
//!   proji uses neither.
//! - `PUT /rest/api/3/priority/move` is described as "Changes the order of issue priorities". The
//!   other endpoints that give a sequence (`PriorityWithSequence`, the priority scheme endpoints)
//!   need "Administer Jira".
//!
//! **What the file does not say:** in which order `priority/search` lists its values. The text names
//! no sort and the `Priority` object has no `sequence` field. This code takes the order of the reply
//! as the site's order, because it is the only non-deprecated read that any user may call, and the
//! pages of one sync are not re-sorted. This is an assumption that no test against real Jira has
//! checked. If a site returns another order, the "priority" sort follows that order. To change the
//! source, replace [`Client::priorities`]: nothing else reads Jira for priorities.

use serde_json::Value;

use crate::api::{ApiError, Client};
use crate::issue::id_of;

/// Priorities per page ("`maxResults`: the maximum number of items to return per page").
const PAGE_SIZE: usize = 100;
/// A guard against a reply that never ends.
const MAX_PAGES: usize = 50;

/// One priority of the site, in the site's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorityInfo {
    /// The priority ID.
    pub id: String,
    /// The priority name.
    pub name: Option<String>,
}

struct Page {
    values: Vec<PriorityInfo>,
    last: bool,
}

fn parse_page(reply: &Value) -> Result<Page, ApiError> {
    let list = reply
        .get("values")
        .and_then(Value::as_array)
        .ok_or(ApiError::BadReply)?;
    let mut values = Vec::new();
    for item in list {
        let id = id_of(item.get("id")).ok_or(ApiError::BadReply)?;
        values.push(PriorityInfo {
            id,
            name: item.get("name").and_then(Value::as_str).map(str::to_owned),
        });
    }
    let last = reply
        .get("isLast")
        .and_then(Value::as_bool)
        .ok_or(ApiError::BadReply)?;
    Ok(Page { values, last })
}

impl Client {
    /// Reads every page of the site's priorities, in the order Jira lists them. A repeated ID keeps
    /// its first place. A reply that is not understood, or that never ends, is a bad reply.
    pub async fn priorities(&self) -> Result<Vec<PriorityInfo>, ApiError> {
        let mut all: Vec<PriorityInfo> = Vec::new();
        let mut start = 0;
        for _ in 0..MAX_PAGES {
            let path =
                format!("/rest/api/3/priority/search?startAt={start}&maxResults={PAGE_SIZE}");
            let page = parse_page(&self.get(&path).await?)?;
            let empty = page.values.is_empty();
            start += page.values.len();
            for value in page.values {
                if !all.iter().any(|seen| seen.id == value.id) {
                    all.push(value);
                }
            }
            if page.last {
                return Ok(all);
            }
            // More pages are promised and this one is empty: it would repeat for ever.
            if empty {
                return Err(ApiError::BadReply);
            }
        }
        Err(ApiError::BadReply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_page_keeps_the_order_of_the_reply() {
        let page = parse_page(&json!({"isLast": true, "values": [
            {"id": "3", "name": "Medium"}, {"id": 1, "name": "Highest"}, {"id": "2"}]}))
        .unwrap();
        let ids: Vec<&str> = page.values.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["3", "1", "2"]);
        assert_eq!(page.values[2].name, None);
        assert!(page.last);
    }

    #[test]
    fn a_page_that_is_not_understood_is_a_bad_reply() {
        for bad in [
            json!([]),
            json!({"isLast": true}),
            json!({"values": []}),
            json!({"isLast": true, "values": [{"name": "no id"}]}),
            json!({"isLast": "yes", "values": []}),
        ] {
            assert!(parse_page(&bad).is_err(), "{bad}");
        }
    }
}
