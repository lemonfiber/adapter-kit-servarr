//! A curator's custom formats and the scores its quality profiles give them, one removed,
//! and those a release's title matches, read from the curator itself.

use async_trait::async_trait;
use lemonfiber_adapter_kit::endpoint::form_encoded;
use lemonfiber_ports::media::TitleKind;
use lemonfiber_ports::service::{
    CustomFormat, CustomFormats, Failure, FormatScore, Matched, Scored, ScoredProfile,
};
use serde::Deserialize;

use super::{Curator, Music, QUALITY_PROFILES, THE_QUALITY_PROFILES};

const CUSTOM_FORMATS: &str = "/customformat";

const PARSE: &str = "/parse";

const THE_CUSTOM_FORMATS: &str = "the custom formats";

const THE_RELEASE_PARSED: &str = "the release, parsed";

const TITLE: &str = "title";

const NOT_READ: &str = "its custom formats are not read";

#[derive(Deserialize)]
struct Format {
    id: u32,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    id: u32,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    min_format_score: i32,
    #[serde(default)]
    cutoff_format_score: i32,
    #[serde(default)]
    format_items: Option<Vec<Item>>,
}

#[derive(Deserialize)]
struct Item {
    format: u32,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    score: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Parsed {
    #[serde(default)]
    custom_formats: Option<Vec<Format>>,
    #[serde(default)]
    series: Option<Profiled>,
    #[serde(default)]
    movie: Option<Profiled>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profiled {
    #[serde(default)]
    quality_profile_id: Option<u32>,
}

impl<M: Music> Curator<M> {
    fn scoring(&self) -> Result<(), Failure> {
        if self.files.kind == TitleKind::Music {
            Err(self.servarr.unsupported(NOT_READ))
        } else {
            Ok(())
        }
    }
}

#[async_trait]
impl<M: Music> CustomFormats for Curator<M> {
    async fn custom_formats(&self) -> Result<Scored, Failure> {
        self.scoring()?;
        let formats: Vec<Format> = self
            .servarr
            .read(CUSTOM_FORMATS, THE_CUSTOM_FORMATS)
            .await?;
        let profiles: Vec<Profile> = self
            .servarr
            .read(QUALITY_PROFILES, THE_QUALITY_PROFILES)
            .await?;
        let named = |id: u32| {
            formats
                .iter()
                .find(|format| format.id == id)
                .and_then(|format| format.name.clone())
        };
        let profiles = profiles
            .into_iter()
            .map(|profile| ScoredProfile {
                id: profile.id,
                name: profile.name.unwrap_or_default(),
                minimum: profile.min_format_score,
                cutoff: profile.cutoff_format_score,
                scores: profile
                    .format_items
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|item| {
                        Some(FormatScore {
                            format: item.name.or_else(|| named(item.format))?,
                            score: item.score,
                        })
                    })
                    .collect(),
            })
            .collect();
        Ok(Scored {
            formats: formats
                .into_iter()
                .map(|format| CustomFormat {
                    id: format.id,
                    name: format.name.unwrap_or_default(),
                })
                .collect(),
            profiles,
        })
    }

    async fn remove_custom_format(&self, id: u32) -> Result<(), Failure> {
        self.scoring()?;
        self.servarr
            .removed(&format!("{CUSTOM_FORMATS}/{id}"))
            .await
    }

    async fn matched(&self, release: &str) -> Result<Matched, Failure> {
        self.scoring()?;
        let query = form_encoded(&[(TITLE, release)]);
        let parsed: Parsed = self
            .servarr
            .read(&format!("{PARSE}?{query}"), THE_RELEASE_PARSED)
            .await?;
        Ok(Matched {
            formats: parsed
                .custom_formats
                .unwrap_or_default()
                .into_iter()
                .filter_map(|format| format.name)
                .collect(),
            profile: parsed
                .series
                .or(parsed.movie)
                .and_then(|title| title.quality_profile_id),
        })
    }
}

#[cfg(test)]
mod tests;
