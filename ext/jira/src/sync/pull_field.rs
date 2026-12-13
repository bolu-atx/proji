//! Finds the site's Development field (story 6.11), so that every issue read asks for it.
//!
//! Every FULL sync reads the field list (`GET /rest/api/3/field`) again, so a field that was added,
//! removed or made again is seen; a delta sync never reads it and uses the saved answer. A new
//! answer, a field or none, is saved with the sync's data (`Batch::pull_field`), so a sync that stops
//! saves nothing. A failed read is never a sync failure: the sync uses the saved answer, and the next
//! full sync asks again. With no field, no issue read asks for it, and every saved summary is kept
//! (`PullField::Absent`): the absence of a field never says "none".

use crate::api::Client;
use crate::pull_summary::find_field;
use crate::store::{Store, pulls};
use crate::sync::cancel::{Cancel, Stopped};

/// What the sync uses.
pub struct Found {
    /// The field to ask for, if any.
    pub field: Option<String>,
    /// A new answer of the field list, to save. `None`: the saved answer was used, or the read failed.
    pub new: Option<Option<String>>,
}

/// The site's Development field: for a full sync, read from the field list; else (or if that read
/// fails) the saved answer. Stops at once when `cancel` is set.
pub async fn find(
    store: &Store,
    client: &Client,
    full: bool,
    cancel: &Cancel,
) -> Result<Found, Stopped> {
    let saved = Found {
        field: pulls::saved_field(store).ok().flatten().flatten(),
        new: None,
    };
    if !full {
        return Ok(saved);
    }
    Ok(match cancel.guard(client.fields()).await? {
        Ok(fields) => {
            let field = find_field(&fields);
            Found {
                new: Some(field.clone()),
                field,
            }
        }
        Err(_) => saved,
    })
}
