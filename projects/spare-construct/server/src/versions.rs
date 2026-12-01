//! A model's versions, on the server (job 19.1, piece A123): the list, and a version opened.
//!
//! A version is a point of the project's log (construct-versions; the commands and the index are
//! construct-api's `cloud::versions`). The list is read through the index, which is brought up to
//! the end of the log first, so it is never behind. Opening a version rebuilds the project as of
//! its point ([`crate::as_of`]: the regenerator the server already has, over the log through that
//! point) and gives the model as a package file holds it, the very file a publish makes of the
//! live model, and an element's parameters as the live model's request gives them.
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
use construct_regen::parameters::ElementView;
use construct_versions::{Settings, Version};
use kit_accounts::rows::Person;
use kit_core::Id;
use kit_store::{FileStore, Kv, Place as KitPlace, read_row};
use serde::Serialize;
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

/// A model's versions, newest first, with the project's settings for the automatic ones.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct VersionList {
    /// When the automatic versions are made.
    pub settings: Settings,
    /// Every version of the model, newest first.
    pub versions: Vec<ListedVersion>,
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
    /// A model's versions, newest first: who, when (the log's own time), the comment, whether a
    /// person named it or the log's rhythm marked it, and its log number.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, or the store fails.
    pub async fn versions(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
    ) -> Result<VersionList, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        let (settings, found) = index::list(&self.kv, project, model).await?;
        let mut versions = Vec::with_capacity(found.len());
        for version in found {
            versions.push(self.listed(version).await?);
        }
        Ok(VersionList { settings, versions })
    }

    /// A version opened: the model as the log made it through the version's point, as a package
    /// file holds it (an element with a shape, with the record it was built from and its shape).
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, the store fails, or `seq` is not a
    /// version of the model.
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
        self.version_at(project, model, seq).await?;
        let as_of = self.as_of(project, model, seq).await?;
        as_of.element(element).await
    }

    /// The version of the model at `seq`, or not found.
    async fn version_at(&self, project: &Id, model: &Id, seq: u64) -> Result<Version, Refusal> {
        index::find(&self.kv, project, model, seq)
            .await?
            .ok_or(Refusal::NotFound)
    }

    /// The model as of `seq`, rebuilt now or kept from a rebuild a moment ago.
    async fn as_of(&self, project: &Id, model: &Id, seq: u64) -> Result<Arc<AsOf>, Refusal> {
        if let Some(kept) = self.as_of.get(project, model, seq) {
            return Ok(kept);
        }
        let built = AsOf::build(&self.kv, self.geometry.clone(), project, model, seq).await?;
        let built = Arc::new(built);
        self.as_of.put(project, model, seq, built.clone());
        Ok(built)
    }

    /// A version with its person's name.
    async fn listed(&self, version: Version) -> Result<ListedVersion, Refusal> {
        let by_name = match Id::parse(&version.by) {
            Ok(id) => {
                let mut snapshot = self.kv.snapshot().await?;
                let row: Option<Person> =
                    read_row(&mut snapshot, &KitPlace::Person(id).key()).await?;
                row.map_or_else(|| version.by.clone(), |person| person.name)
            }
            Err(_) => version.by.clone(),
        };
        Ok(ListedVersion { version, by_name })
    }
}
