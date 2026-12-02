//! A model's versions, on the server (job 19.1, piece A123): the list, and a version opened.
//!
//! A version is a point of the project's log (construct-versions; the commands and the index are
//! construct-api's `cloud::versions`). The list is read from the written rows and the entries
//! after them, which are folded in memory, so it is never behind the log and a read writes nothing
//! to the project (the rows are written by the shape keeper, [`crate::shapes`]). It is paged,
//! newest first. Opening a version rebuilds the project as of its point ([`crate::as_of`]: the
//! regenerator the server already has, over the log through that point, on a thread of its own, one
//! build for a point however many ask, and a few builds at a time) and gives the model as a
//! package file holds it, the very file a publish makes of the live model, and an element's
//! parameters as the live model's request gives them.
//!
//! Saving a version and setting the automatic ones are edits through the log like any other
//! (`version.save`, `version.settings`), which a person's page sends over the live channel and
//! [`Service::edit`] sends from the server.
//!
//! Everything here is read-only and behind the same check as reading the model (`model.read`).
//! Depends on the service, the as-of rebuild and construct-api's index. Nothing here is interim.

use crate::as_of::AsOf;
use crate::service::{PackageFile, Refusal, Service};
use construct_api::cloud::Target;
use construct_api::cloud::versions as index;
use construct_api::cloud::versions::Page;
use construct_regen::parameters::ElementView;
use construct_versions::{Settings, Version};
use kit_accounts::rows::Person;
use kit_core::Id;
use kit_store::{FileStore, Kv, Place as KitPlace, read_row};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;

/// One version in a list: the version, and the name of the person who made it.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ListedVersion {
    /// The version: its log number, person, time, kind, rule and comment.
    #[serde(flatten)]
    pub version: Version,
    /// The person's name as people see it (their ID where they have none).
    pub by_name: String,
}

/// A page of a model's versions, newest first, with the project's settings for the automatic ones.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct VersionList {
    /// When the automatic versions are made.
    pub settings: Settings,
    /// The versions of the page, newest first.
    pub versions: Vec<ListedVersion>,
    /// Rows of this model's versions that could not be read as a version and are left out.
    pub skipped: usize,
    /// When there are older versions, the number to ask `before` for the next page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<u64>,
}

/// A version opened: the model as it stood, as a package file holds it, and which version it is.
#[derive(Serialize, Debug)]
pub struct VersionFile {
    /// The model as the version's point of the log made it.
    #[serde(flatten)]
    pub file: PackageFile,
    /// Which version it is.
    pub version: ListedVersion,
}

impl<K: Kv, F: FileStore> Service<K, F> {
    /// A page of a model's versions, newest first: who, when (the log's own time), the comment,
    /// whether a person named it or the log's rhythm marked it, and its log number.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, or the store fails.
    pub async fn versions(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
        page: Page,
    ) -> Result<VersionList, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        let found = index::list(&self.kv, project, model, page).await?;
        // One read of a person's name for each person on the page, not for each version.
        let mut names = BTreeMap::new();
        let mut versions = Vec::with_capacity(found.versions.len());
        for version in found.versions {
            versions.push(self.listed_with(version, &mut names).await?);
        }
        Ok(VersionList {
            settings: found.settings,
            versions,
            skipped: found.skipped,
            next: found.next,
        })
    }

    /// A version opened: the model as the log made it through the version's point, as a package
    /// file holds it (an element with a shape, with the record it was built from and its shape).
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, the store fails, `seq` is not a
    /// version of the model, or the model's edition is not the one this server builds.
    pub async fn version_file(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
        seq: u64,
    ) -> Result<VersionFile, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        let version = self.version_at(project, model, seq).await?;
        let as_of = self.as_of(project, model, seq).await?;
        let file = as_of.package().await?;
        let version = self.listed(version).await?;
        Ok(VersionFile { file, version })
    }

    /// An element's category, type and parameters as they were at a version.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, the store fails, `seq` is not a
    /// version of the model, or the element was not there then.
    pub async fn version_parameters(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
        seq: u64,
        element: &Id,
    ) -> Result<ElementView, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        // A page asks for an element's parameters at every element it picks in an open version. A
        // point that is kept was a version when it was built (only a version is ever built), and
        // it still is: the log never changes. So the read of the log that finds a version (up to
        // `MAX_UNWRITTEN` entries folded, on this worker) is made when the point is built, and not
        // at each ask.
        if let Some(kept) = self.as_of.peek(project, model, seq) {
            return kept.element(element).await;
        }
        self.version_at(project, model, seq).await?;
        let as_of = self.as_of(project, model, seq).await?;
        as_of.element(element).await
    }

    /// How many rebuilds of a version this server has made: a point asked for by many at once, or
    /// again while it is kept, is one.
    #[must_use]
    pub fn version_rebuilds(&self) -> usize {
        self.as_of.rebuilds()
    }

    /// The version of the model at `seq`, or not found.
    async fn version_at(&self, project: &Id, model: &Id, seq: u64) -> Result<Version, Refusal> {
        index::find(&self.kv, project, model, seq)
            .await?
            .ok_or(Refusal::NotFound)
    }

    /// The model as of `seq`, rebuilt now (on a thread of its own, once however many ask, a few at
    /// a time on the server) or kept from a rebuild a moment ago.
    async fn as_of(&self, project: &Id, model: &Id, seq: u64) -> Result<Arc<AsOf>, Refusal> {
        let (kv, geometry) = (self.kv.clone(), self.geometry.clone());
        let (rebuilt_project, rebuilt_model) = (project.clone(), model.clone());
        self.as_of
            .get_or_build(project, model, seq, move || {
                AsOf::build_off_workers(kv, geometry, rebuilt_project, rebuilt_model, seq)
            })
            .await
    }

    /// A version with its person's name.
    async fn listed(&self, version: Version) -> Result<ListedVersion, Refusal> {
        self.listed_with(version, &mut BTreeMap::new()).await
    }

    /// A version with its person's name, read once for each person into `names`.
    async fn listed_with(
        &self,
        version: Version,
        names: &mut BTreeMap<String, String>,
    ) -> Result<ListedVersion, Refusal> {
        if let Some(known) = names.get(&version.by) {
            return Ok(ListedVersion {
                by_name: known.clone(),
                version,
            });
        }
        let by_name = match Id::parse(&version.by) {
            Ok(id) => {
                let mut snapshot = self.kv.snapshot().await?;
                let row: Option<Person> =
                    read_row(&mut snapshot, &KitPlace::Person(id).key()).await?;
                row.map_or_else(|| version.by.clone(), |person| person.name)
            }
            Err(_) => version.by.clone(),
        };
        names.insert(version.by.clone(), by_name.clone());
        Ok(ListedVersion { version, by_name })
    }
}

/// A read of the versions that did not answer, as the words a person sees: a store that failed is
/// not told in detail; a log too long to read on the spot is, with how to go on.
impl From<index::ReadError> for Refusal {
    fn from(error: index::ReadError) -> Self {
        match error {
            index::ReadError::Store(failure) => Self::Failed(failure),
            behind @ index::ReadError::NotWrittenYet { .. } => Self::Bad(behind.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Refusal, index};
    use kit_store::StoreError;

    #[test]
    fn a_log_too_long_to_read_on_the_spot_is_turned_back_in_words() {
        let behind = index::ReadError::NotWrittenYet { entries: 12_345 };
        match Refusal::from(behind) {
            Refusal::Bad(words) => assert_eq!(
                words,
                "The versions of this project have not been written down yet (12345 entries of its log to go), and the log is too long to read them out of on the spot. They are written while a model of the project is open: try again in a moment."
            ),
            other => panic!("expected words, got {other:?}"),
        }
    }

    #[test]
    fn a_store_that_failed_is_a_failure_not_words() {
        let failed = index::ReadError::Store(StoreError::Unavailable("down".to_owned()));
        assert!(matches!(
            Refusal::from(failed),
            Refusal::Failed(StoreError::Unavailable(_))
        ));
    }
}
