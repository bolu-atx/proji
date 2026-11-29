//! The projects and the date fields that Jira offers, for the pickers. Only a person's press starts
//! it (a request, with the token of the saved settings). It saves nothing.
//!
//! The field list can hold several fields with the same name, so a row shows the name AND the ID, and
//! the choice is the ID. Only fields that hold a day (`date`) are offered.

use nsh_core::prelude::{background, blocking};

use crate::api::ApiError;
use crate::fields::FieldInfo;
use crate::onboarding::projects::{self, Listed, MAX_PAGES, PAGE_SIZE};
use crate::onboarding::session::connect_problem;

use super::hold::Hold;
use super::view::{ChoiceField, ChoiceProject, JiraChoices};
use super::{Ctx, prepare};

fn empty(stale: bool) -> JiraChoices {
    JiraChoices {
        stale,
        ok: false,
        problem: None,
        projects: Vec::new(),
        fields: Vec::new(),
        note: String::new(),
    }
}

/// The rows for a project list and a field list. Pure.
pub fn rows(listed: &Listed, fields: &[FieldInfo]) -> JiraChoices {
    let projects: Vec<ChoiceProject> = listed
        .projects
        .iter()
        .map(|project| ChoiceProject {
            key: project.key.clone(),
            title: if project.name.is_empty() {
                project.key.clone()
            } else {
                format!("{} ({})", project.name, project.key)
            },
        })
        .collect();
    let mut dates: Vec<&FieldInfo> = fields.iter().filter(|field| field.is_date()).collect();
    dates.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    let fields: Vec<ChoiceField> = dates
        .into_iter()
        .map(|field| ChoiceField {
            id: field.id.clone(),
            title: format!("{} ({})", field.name, field.id),
        })
        .collect();
    let mut note = format!(
        "{} projects and {} date fields.",
        projects.len(),
        fields.len()
    );
    if listed.truncated {
        note.push_str(&format!(
            " The project list was cut off after {} projects, so some are missing.",
            MAX_PAGES * PAGE_SIZE
        ));
    }
    if listed.skipped > 0 {
        note.push_str(&format!(
            " {} left out because proji cannot use their keys.",
            listed.skipped
        ));
    }
    JiraChoices {
        stale: false,
        ok: true,
        problem: None,
        projects,
        fields,
        note,
    }
}

/// Reads both lists. A newer call, or a reset, makes the answer stale.
pub async fn load(ctx: &Ctx, hold: &Hold) -> Result<JiraChoices, String> {
    let attempt = hold.begin();
    let for_prepare = ctx.clone();
    let prepared = match blocking(move || prepare(&for_prepare))
        .await
        .map_err(super::stopped)?
    {
        Ok(prepared) => prepared,
        Err(problem) => {
            return Ok(if hold.is_current(attempt) {
                JiraChoices {
                    problem: Some(problem),
                    ..empty(false)
                }
            } else {
                empty(true)
            });
        }
    };
    let client = prepared.client.clone();
    let handle = background(async move {
        let listed = projects::list(&client).await?;
        let fields = client.fields().await?;
        Ok::<_, ApiError>((listed, fields))
    });
    let abort = handle.abort_handle();
    hold.set_abort(attempt, Box::new(move || abort.abort()));
    let answer = handle.await;
    if !hold.is_current(attempt) {
        return Ok(empty(true));
    }
    hold.clear_abort(attempt);
    Ok(match answer {
        Ok(Ok((listed, fields))) => rows(&listed, &fields),
        Ok(Err(error)) => JiraChoices {
            problem: Some(connect_problem(error, &prepared.config.site)),
            ..empty(false)
        },
        Err(_) => empty(true),
    })
}
