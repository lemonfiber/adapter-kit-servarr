use std::collections::BTreeSet;

use async_trait::async_trait;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::media::Kind;
use lemonfiber_ports::service::{
    Clearing, CuratedFile, CuratorId, DeletedFile, Deletion, EpisodeNumbers, Failure,
};
use serde::Deserialize;
use serde_json::json;

use super::kind::Shape as _;
use super::{Curator, Music, THE_EPISODES};

const THE_FILES: &str = "the files it holds of the title";

#[derive(Deserialize)]
struct FileResource {
    id: i64,
    #[serde(default)]
    path: String,
    #[serde(default)]
    size: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpisodeResource {
    id: i64,
    #[serde(default)]
    season_number: u32,
    #[serde(default)]
    episode_number: u32,
    #[serde(default)]
    episode_file_id: i64,
}

#[derive(Default)]
struct Held {
    files: Vec<FileResource>,
    episodes: Vec<EpisodeResource>,
}

impl Held {
    fn of(&self, file: i64) -> Vec<EpisodeNumbers> {
        let mut numbers: Vec<EpisodeNumbers> = self
            .episodes
            .iter()
            .filter(|episode| episode.episode_file_id == file)
            .map(|episode| EpisodeNumbers {
                season: episode.season_number,
                number: episode.episode_number,
            })
            .collect();
        numbers.sort_by_key(|one| (one.season, one.number));
        numbers
    }

    fn holds(&self, file: i64) -> bool {
        self.files.iter().any(|held| held.id == file)
    }

    fn parts_of(&self, files: &BTreeSet<i64>) -> Vec<i64> {
        self.episodes
            .iter()
            .filter(|episode| files.contains(&episode.episode_file_id))
            .map(|episode| episode.id)
            .collect()
    }
}

#[async_trait]
impl<M: Music> Clearing for Curator<M> {
    async fn files(&self, kind: Kind, id: &CuratorId) -> Result<Vec<CuratedFile>, Failure> {
        let kind = self.filing(kind)?;
        let id = self.own(id)?;
        let held = self.held_files(kind, id).await?;
        Ok(held
            .files
            .iter()
            .map(|file| CuratedFile {
                id: CuratorId::from(file.id),
                episodes: held.of(file.id),
                path: file.path.clone(),
                size: file.size,
            })
            .collect())
    }

    async fn delete_files(
        &self,
        kind: Kind,
        id: &CuratorId,
        files: &[CuratorId],
    ) -> Result<Vec<DeletedFile>, Failure> {
        let kind = self.filing(kind)?;
        let id = self.own(id)?;
        let named = files
            .iter()
            .map(|file| self.own(file))
            .collect::<Result<Vec<i64>, Failure>>()?;
        let held = self.held_files(kind, id).await?;
        let present: BTreeSet<i64> = named
            .iter()
            .copied()
            .filter(|file| held.holds(*file))
            .collect();
        if !present.is_empty() {
            let (path, body) = kind.unmonitoring(id, &held.parts_of(&present));
            self.servarr
                .done(Method::Put, path, Some(body.to_string()))
                .await?;
            self.servarr
                .done(
                    Method::Delete,
                    &format!("/{}/bulk", kind.file_endpoint()),
                    Some(json!({ kind.file_ids_field(): present }).to_string()),
                )
                .await?;
        }
        Ok(files
            .iter()
            .zip(named)
            .map(|(file, number)| DeletedFile {
                id: file.clone(),
                came_to: if present.contains(&number) {
                    Deletion::Deleted
                } else {
                    Deletion::AlreadyGone
                },
            })
            .collect())
    }
}

impl<M: Music> Curator<M> {
    async fn held_files(&self, kind: Kind, id: i64) -> Result<Held, Failure> {
        let Some(files) = self
            .servarr
            .find::<Vec<FileResource>>(
                &format!("/{}?{}={id}", kind.file_endpoint(), kind.owner_param()),
                THE_FILES,
            )
            .await?
        else {
            return Ok(Held::default());
        };
        let episodes = match kind.parts() {
            Some((endpoint, filter)) if !files.is_empty() => {
                self.servarr
                    .read(&format!("/{endpoint}?{filter}={id}"), THE_EPISODES)
                    .await?
            }
            _ => Vec::new(),
        };
        Ok(Held { files, episodes })
    }
}

#[cfg(test)]
mod tests;
