//! What a project's or a model's name and number may be (plan job 26.1), checked by the commands
//! that give them, in the command's own transaction: a name that is blank or too long, a number
//! that is too long, and a name or a number another of the hub's projects has (in the bin too, so
//! restoring one never makes two), or a name another model of the team's WIP folder has. Two people
//! asking at once are ordered one after the other by the log, so they can't both take one name.
//! The server's routes say the same words, from the same functions.

use construct_model::keys::{Place, list};
use construct_model::rows::{Model, Project};
use kit_core::Id;
use kit_store::{Reader, StoreError, read_row, scan_rows};

/// The most characters a hub's, project's, team's, model's or package's name may have.
pub const LONGEST_NAME: usize = 200;

/// The most characters a project's number may have.
pub const LONGEST_NUMBER: usize = 50;

/// A name as given, without the spaces around it, or why it can't be one: `what` names the thing
/// named, as in "project".
///
/// # Errors
///
/// A name that is blank or longer than [`LONGEST_NAME`] characters, in words.
pub fn name(text: &str, what: &str) -> Result<String, String> {
    let name = text.trim();
    if name.is_empty() {
        return Err(format!("A {what} needs a name."));
    }
    if name.chars().count() > LONGEST_NAME {
        return Err(format!(
            "A {what}'s name can have at most {LONGEST_NAME} characters."
        ));
    }
    Ok(name.to_owned())
}

/// A project's number as given, without the spaces around it (empty text is none), or why it
/// can't be one.
///
/// # Errors
///
/// A number longer than [`LONGEST_NUMBER`] characters, in words.
pub fn number(text: &str) -> Result<String, String> {
    let number = text.trim();
    if number.chars().count() > LONGEST_NUMBER {
        return Err(format!(
            "A project's number can have at most {LONGEST_NUMBER} characters."
        ));
    }
    Ok(number.to_owned())
}

/// A project's number: empty text for none.
///
/// # Errors
///
/// A store error.
pub async fn number_of<R: Reader>(reader: &mut R, project: &Id) -> Result<String, StoreError> {
    let number: Option<String> =
        read_row(reader, &Place::ProjectNumber(project.clone()).key()).await?;
    Ok(number.unwrap_or_default())
}

/// Why another project of `hub` than `except`, in the bin or not, stops one being called `name`
/// or numbered `number`: the words to refuse with, or `None`. Names are compared without regard to
/// case; an empty number clashes with nothing.
///
/// # Errors
///
/// A store error.
pub async fn project_clash<R: Reader>(
    reader: &mut R,
    hub: &Id,
    name: &str,
    number: &str,
    except: Option<&Id>,
) -> Result<Option<String>, StoreError> {
    let name = name.to_lowercase();
    for (key, _) in reader.scan(&list::hub_projects(hub)).await? {
        let Some(Place::HubProject { project, .. }) = Place::parse(&key) else {
            continue;
        };
        if except == Some(&project) {
            continue;
        }
        let row: Option<Project> = read_row(reader, &Place::Project(project.clone()).key()).await?;
        let Some(row) = row else { continue };
        if row.name.to_lowercase() == name {
            return Ok(Some(format!(
                "This hub has a project named {} already.",
                row.name
            )));
        }
        if !number.is_empty() && number_of(reader, &project).await? == number {
            return Ok(Some(format!(
                "This hub has a project numbered {number} already."
            )));
        }
    }
    Ok(None)
}

/// The model of `team`'s WIP folder other than `except` that is called `name`, compared without
/// regard to case, if any. A model in the bin is in no folder, so it never clashes: a model put
/// there when its making failed doesn't stop a second try.
///
/// # Errors
///
/// A store error.
pub async fn model_clash<R: Reader>(
    reader: &mut R,
    project: &Id,
    team: &Id,
    name: &str,
    except: &Id,
) -> Result<Option<Model>, StoreError> {
    let name = name.to_lowercase();
    let models: Vec<Model> = scan_rows(reader, &list::models(project)).await?;
    for model in models {
        if model.team != *team || model.id == *except || model.name.to_lowercase() != name {
            continue;
        }
        let binned = Place::ModelBinned {
            project: project.clone(),
            model: model.id.clone(),
        };
        if reader.get(&binned.key()).await?.is_none() {
            return Ok(Some(model));
        }
    }
    Ok(None)
}

/// The words for [`model_clash`]'s model.
#[must_use]
pub fn model_named(other: &Model) -> String {
    format!(
        "This team's WIP folder has a model named {} already.",
        other.name
    )
}
