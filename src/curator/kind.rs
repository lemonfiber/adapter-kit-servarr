use lemonfiber_ports::media::Kind;

pub(crate) trait Shape: Sized {
    fn upgrade_command(self) -> &'static str;

    fn release_id_param(self) -> &'static str;

    fn library_endpoint(self) -> &'static str;

    fn history_filter(self) -> &'static str;

    fn owner_param(self) -> &'static str;

    fn parts(self) -> Option<(&'static str, &'static str)>;

    fn reference_field(self) -> &'static str;

    fn search_option(self) -> &'static str;

    fn only_field(self) -> (&'static str, serde_json::Value);

    fn catalogue(self) -> &'static str;

    fn exclusion_param(self) -> &'static str;

    fn title_search(self, id: i64) -> serde_json::Value;

    fn episode_detail(self) -> &'static str;

    fn file_endpoint(self) -> &'static str;

    fn file_ids_field(self) -> &'static str;

    fn unmonitoring(self, title: i64, parts: &[i64]) -> (&'static str, serde_json::Value);
}

impl Shape for Kind {
    fn upgrade_command(self) -> &'static str {
        match self {
            Kind::Tv => "CutoffUnmetEpisodeSearch",
            Kind::Movies => "CutoffUnmetMoviesSearch",
        }
    }

    fn release_id_param(self) -> &'static str {
        match self {
            Kind::Tv => "episodeId",
            Kind::Movies => "movieId",
        }
    }

    fn library_endpoint(self) -> &'static str {
        match self {
            Kind::Tv => "series",
            Kind::Movies => "movie",
        }
    }

    fn history_filter(self) -> &'static str {
        match self {
            Kind::Tv => "seriesIds",
            Kind::Movies => "movieIds",
        }
    }

    fn owner_param(self) -> &'static str {
        match self {
            Kind::Tv => "seriesId",
            Kind::Movies => "movieId",
        }
    }

    fn parts(self) -> Option<(&'static str, &'static str)> {
        match self {
            Kind::Tv => Some(("episode", "seriesId")),
            Kind::Movies => None,
        }
    }

    fn reference_field(self) -> &'static str {
        match self {
            Kind::Tv => "tvdbId",
            Kind::Movies => "tmdbId",
        }
    }

    fn search_option(self) -> &'static str {
        match self {
            Kind::Tv => "searchForMissingEpisodes",
            Kind::Movies => "searchForMovie",
        }
    }

    fn only_field(self) -> (&'static str, serde_json::Value) {
        match self {
            Kind::Tv => ("seasonFolder", serde_json::Value::Bool(true)),
            Kind::Movies => (
                "minimumAvailability",
                serde_json::Value::String("released".to_owned()),
            ),
        }
    }

    fn catalogue(self) -> &'static str {
        match self {
            Kind::Tv => "tvdb",
            Kind::Movies => "tmdb",
        }
    }

    fn exclusion_param(self) -> &'static str {
        match self {
            Kind::Tv => "addImportListExclusion",
            Kind::Movies => "addImportExclusion",
        }
    }

    fn title_search(self, id: i64) -> serde_json::Value {
        match self {
            Kind::Tv => serde_json::json!({ "name": "MissingEpisodeSearch", "seriesId": id }),
            Kind::Movies => serde_json::json!({ "name": "MoviesSearch", "movieIds": [id] }),
        }
    }

    fn episode_detail(self) -> &'static str {
        match self {
            Kind::Tv => "&includeEpisode=true",
            Kind::Movies => "",
        }
    }

    fn file_endpoint(self) -> &'static str {
        match self {
            Kind::Tv => "episodefile",
            Kind::Movies => "moviefile",
        }
    }

    fn file_ids_field(self) -> &'static str {
        match self {
            Kind::Tv => "episodeFileIds",
            Kind::Movies => "movieFileIds",
        }
    }

    fn unmonitoring(self, title: i64, parts: &[i64]) -> (&'static str, serde_json::Value) {
        match self {
            Kind::Tv => (
                "/episode/monitor",
                serde_json::json!({ "episodeIds": parts, "monitored": false }),
            ),
            Kind::Movies => (
                "/movie/editor",
                serde_json::json!({ "movieIds": [title], "monitored": false }),
            ),
        }
    }
}
