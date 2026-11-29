//! The account and the projects: `GET /rest/api/3/myself` and
//! `GET /rest/api/3/project/{key}`.

use serde_json::Value;

use crate::api::{ApiError, Client};
use crate::config::is_project_key;

/// The account that the token belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// The account ID. Assignment needs it.
    pub account_id: String,
    /// The display name.
    pub display_name: Option<String>,
}

/// A project that the account can see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectInfo {
    /// The project ID.
    pub id: String,
    /// The project key.
    pub key: String,
    /// The project name.
    pub name: Option<String>,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

impl Client {
    /// Asks who the token belongs to. A 401 means Jira does not accept the
    /// email and token.
    pub async fn myself(&self) -> Result<Account, ApiError> {
        let reply = self.get("/rest/api/3/myself").await?;
        let account_id = text(&reply, "accountId")
            .filter(|id| !id.is_empty())
            .ok_or(ApiError::BadReply)?;
        Ok(Account {
            account_id,
            display_name: text(&reply, "displayName"),
        })
    }

    /// Looks one project up by key. Jira answers 404 both when the project does
    /// not exist and when the account may not see it.
    pub async fn project(&self, key: &str) -> Result<ProjectInfo, ApiError> {
        if !is_project_key(key) {
            return Err(ApiError::NotFound);
        }
        let reply = self.get(&format!("/rest/api/3/project/{key}")).await?;
        Ok(ProjectInfo {
            id: text(&reply, "id").ok_or(ApiError::BadReply)?,
            key: text(&reply, "key").ok_or(ApiError::BadReply)?,
            name: text(&reply, "name"),
        })
    }
}
