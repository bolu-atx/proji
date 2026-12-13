//! The field list: `GET /rest/api/3/field`, and the check of the start date
//! field.
//!
//! The list can hold two fields with the same name, so the start field is
//! chosen by ID, never by name. See `docs/timeline.md`.

use serde_json::Value;

use crate::api::{ApiError, Client};

/// One field of the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldInfo {
    /// The field ID, such as `customfield_10015`.
    pub id: String,
    /// The name. It is not unique.
    pub name: String,
    /// The schema's data type, such as `date`, `datetime` or `string`.
    pub schema_type: Option<String>,
    /// The schema's `custom` type of a custom field, such as
    /// `com.atlassian.jira.plugins.jira-development-integration-plugin:devsummarycf`.
    pub schema_custom: Option<String>,
}

impl FieldInfo {
    /// True for a field that holds a calendar day without a time: schema type
    /// `date`. A `datetime` field is not accepted.
    pub fn is_date(&self) -> bool {
        self.schema_type.as_deref() == Some("date")
    }
}

/// What the field list says about the configured start date field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartFieldCheck {
    /// The field exists and holds a day.
    Ok {
        /// Its name, for display.
        name: String,
    },
    /// No field has this ID.
    Missing,
    /// The field exists, but it is not a date field.
    WrongType {
        /// Its name, for display.
        name: String,
    },
}

/// Looks the configured ID up in the list. It never picks another field.
pub fn check_start_field(fields: &[FieldInfo], id: &str) -> StartFieldCheck {
    match fields.iter().find(|field| field.id == id) {
        None => StartFieldCheck::Missing,
        Some(field) if field.is_date() => StartFieldCheck::Ok {
            name: field.name.clone(),
        },
        Some(field) => StartFieldCheck::WrongType {
            name: field.name.clone(),
        },
    }
}

fn parse_fields(reply: &Value) -> Result<Vec<FieldInfo>, ApiError> {
    let list = reply.as_array().ok_or(ApiError::BadReply)?;
    let mut fields = Vec::new();
    for item in list {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .ok_or(ApiError::BadReply)?;
        fields.push(FieldInfo {
            id: id.to_owned(),
            name: item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            schema_type: item
                .get("schema")
                .and_then(|schema| schema.get("type"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            schema_custom: item
                .get("schema")
                .and_then(|schema| schema.get("custom"))
                .and_then(Value::as_str)
                .map(str::to_owned),
        });
    }
    Ok(fields)
}

impl Client {
    /// Lists the fields of the site.
    pub async fn fields(&self) -> Result<Vec<FieldInfo>, ApiError> {
        parse_fields(&self.get("/rest/api/3/field").await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list() -> Vec<FieldInfo> {
        parse_fields(&json!([
            {"id": "duedate", "name": "Due date", "schema": {"type": "date"}},
            {"id": "customfield_10015", "name": "Start date", "schema": {"type": "date", "custom": "com.atlassian.jira.plugin.system.customfieldtypes:datepicker"}},
            {"id": "customfield_10016", "name": "Start date", "schema": {"type": "datetime"}},
            {"id": "customfield_10017", "name": "Start date", "schema": {"type": "string"}},
            {"id": "customfield_10018", "name": "No schema"}
        ]))
        .unwrap()
    }

    #[test]
    fn the_start_field_is_chosen_by_id_never_by_name() {
        let fields = list();
        assert_eq!(
            check_start_field(&fields, "customfield_10015"),
            StartFieldCheck::Ok {
                name: "Start date".into()
            }
        );
        // Three fields share the name. Only the ID decides.
        assert_eq!(
            check_start_field(&fields, "customfield_10016"),
            StartFieldCheck::WrongType {
                name: "Start date".into()
            }
        );
        assert_eq!(
            check_start_field(&fields, "customfield_10017"),
            StartFieldCheck::WrongType {
                name: "Start date".into()
            }
        );
        assert_eq!(
            check_start_field(&fields, "customfield_10018"),
            StartFieldCheck::WrongType {
                name: "No schema".into()
            }
        );
    }

    #[test]
    fn an_unavailable_field_is_missing_and_no_other_field_is_chosen() {
        assert_eq!(
            check_start_field(&list(), "customfield_99999"),
            StartFieldCheck::Missing
        );
        assert_eq!(
            check_start_field(&[], "customfield_10015"),
            StartFieldCheck::Missing
        );
    }

    #[test]
    fn a_reply_that_is_not_a_list_of_fields_is_a_bad_reply() {
        assert_eq!(
            parse_fields(&json!({"fields": []})),
            Err(ApiError::BadReply)
        );
        assert_eq!(
            parse_fields(&json!([{"name": "x"}])),
            Err(ApiError::BadReply)
        );
    }
}
