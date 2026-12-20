use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_ports::digest::sha256;
use lemonfiber_ports::media::TitleKind;
use lemonfiber_ports::service::stage::{Outcome, Stage, HISTORY_HORIZON};
use lemonfiber_ports::service::{
    CuratorId, FoundItem, ItemPart, Pipeline, QueueItem, StuckItem, TraceEvent,
};
use lemonfiber_ports::Instant;

use crate::testing::{api, asked, films, music, television};

const LIBRARY: &str = r#"[
    {"id":1,"title":"Big Buck Bunny","year":2008,"monitored":true},
    {"id":2,"title":"Sintel","year":0},
    {"id":3,"title":"Tears of Steel"}
]"#;

#[tokio::test]
async fn the_library_says_each_item_and_the_year_it_came_out_where_known() {
    let fake = Fake::always(Answer::reply(200, LIBRARY));
    let library = television(&fake).library(TitleKind::Tv).await;
    assert_eq!(
        library.ok().map(|all| all
            .into_iter()
            .map(|one| (one.id, one.year, one.monitored))
            .collect::<Vec<_>>()),
        Some(vec![
            (CuratorId::from(1), Some(2008), true),
            (CuratorId::from(2), None, false),
            (CuratorId::from(3), None, false)
        ])
    );
    assert_eq!(asked(&fake), [api("/series")]);
}

#[tokio::test]
async fn the_library_answers_each_items_catalogue_reference_where_the_curator_holds_one() {
    let series = Fake::always(Answer::reply(
        200,
        r#"[{"id":1,"title":"Firefly","tvdbId":78874,"tmdbId":1437},{"id":2,"title":"Pilot","tvdbId":0},{"id":3,"title":"Unmatched"}]"#,
    ));
    let films_held = Fake::always(Answer::reply(
        200,
        r#"[{"id":1,"title":"Sintel","tmdbId":45745,"tvdbId":5},{"id":2,"title":"Unmatched","tmdbId":0}]"#,
    ));
    let referenced = |found: Result<Vec<FoundItem>, _>| {
        found.ok().map(|all| {
            all.into_iter()
                .map(|one| (one.id, one.reference))
                .collect::<Vec<_>>()
        })
    };

    assert_eq!(
        referenced(television(&series).library(TitleKind::Tv).await),
        Some(vec![
            (CuratorId::from(1), Some(78_874)),
            (CuratorId::from(2), None),
            (CuratorId::from(3), None)
        ])
    );
    assert_eq!(
        referenced(films(&films_held).library(TitleKind::Movies).await),
        Some(vec![
            (CuratorId::from(1), Some(45_745)),
            (CuratorId::from(2), None)
        ])
    );
}

/// `GET /api/v3/series` as the pinned Sonarr 4.0.20.3014 answered it holding one series:
/// `lscr.io/linuxserver/sonarr@sha256:dffc730adcb8b4f4342792fbb27fcad9c62fb8660523f2aeb082416980d7fe0c`.
const SONARR_SERIES: &str = include_str!("recorded/sonarr-series.json");

/// `GET /api/v3/movie` as the pinned Radarr 7.0.3.10918 answered it holding one film:
/// `lscr.io/linuxserver/radarr@sha256:044788f5508b7f67a3e0368cdd142c77c4d4cd5aec2efaba53e1a68b6b6231e7`.
const RADARR_MOVIES: &str = include_str!("recorded/radarr-movie.json");

#[tokio::test]
async fn the_pinned_curators_answer_a_series_by_its_tvdb_id_and_a_film_by_its_tmdb_id() {
    let series = Fake::always(Answer::reply(200, SONARR_SERIES));
    let held_films = Fake::always(Answer::reply(200, RADARR_MOVIES));

    assert!(television(&series)
        .library(TitleKind::Tv)
        .await
        .is_ok_and(|all| all.iter().map(|one| one.reference).eq([Some(78_874)])));
    assert!(films(&held_films)
        .library(TitleKind::Movies)
        .await
        .is_ok_and(|all| all.iter().map(|one| one.reference).eq([Some(45_745)])));
}

#[tokio::test]
async fn an_album_answers_no_catalogue_reference() {
    let fake = Fake::always(Answer::reply(
        200,
        r#"[{"id":7,"title":"Kind of Blue","tvdbId":1,"tmdbId":2}]"#,
    ));

    assert!(music(&fake)
        .library(TitleKind::Music)
        .await
        .is_ok_and(|all| all.iter().all(|one| one.reference.is_none())));
}

#[tokio::test]
async fn items_are_found_in_the_library_by_their_title_whatever_its_case() {
    let fake = Fake::always(Answer::reply(200, LIBRARY));
    assert_eq!(
        films(&fake)
            .find_items(TitleKind::Movies, "BUNNY")
            .await
            .ok(),
        Some(vec![FoundItem {
            id: CuratorId::from(1),
            title: "Big Buck Bunny".to_owned(),
            year: Some(2008),
            monitored: true,
            has_file: None,
            reference: None,
        }])
    );
    assert_eq!(asked(&fake), [api("/movie")]);
}

#[tokio::test]
async fn an_items_history_keeps_the_events_it_knows_newest_first() {
    let fake = Fake::always(Answer::reply(
        200,
        r#"{"records":[
            {"eventType":"downloadFolderImported","date":"2026-10-02T10:00:00Z","episodeId":31},
            {"eventType":"episodeFileRenamed","date":"2026-10-02T09:00:00Z"},
            {"eventType":"grabbed","date":"2026-10-01T10:00:00Z","episodeId":31}
        ]}"#,
    ));
    let history = television(&fake)
        .item_history(TitleKind::Tv, &CuratorId::from(7))
        .await;
    assert_eq!(
        history.ok(),
        Some(vec![
            TraceEvent {
                outcome: Outcome::Imported,
                at: Some(Instant::from_seconds(1_790_935_200)),
                part: Some(CuratorId::from(31)),
            },
            TraceEvent {
                outcome: Outcome::Grabbed,
                at: Some(Instant::from_seconds(1_790_848_800)),
                part: Some(CuratorId::from(31)),
            },
        ])
    );
    assert_eq!(
        asked(&fake),
        [api(&format!(
            "/history?page=1&pageSize={HISTORY_HORIZON}&sortKey=date&sortDirection=descending&seriesIds=7"
        ))]
    );
}

#[tokio::test]
async fn a_films_history_is_asked_for_by_its_movie() {
    let fake = Fake::always(Answer::reply(200, r#"{"records":[]}"#));
    assert_eq!(
        films(&fake)
            .item_history(TitleKind::Movies, &CuratorId::from(4))
            .await
            .ok(),
        Some(Vec::new())
    );
    assert!(asked(&fake).iter().all(|url| url.ends_with("&movieIds=4")));
}

#[tokio::test]
async fn an_items_queue_is_read_across_every_page_for_that_item_alone() {
    let first: String = format!(
        r#"{{"totalRecords":201,"records":[{}]}}"#,
        (0..200)
            .map(|_| r#"{"seriesId":8,"trackedDownloadState":"downloading","trackedDownloadStatus":"ok"}"#)
            .collect::<Vec<_>>()
            .join(",")
    );
    let first: &'static str = Box::leak(first.into_boxed_str());
    let fake = Fake::by_path(vec![
        ("page=1&", Answer::reply(200, first)),
        (
            "page=2&",
            Answer::reply(
                200,
                r#"{"totalRecords":201,"records":[{"seriesId":7,"episodeId":31,"trackedDownloadState":"importPending","trackedDownloadStatus":"warning"}]}"#,
            ),
        ),
    ]);
    let queued = television(&fake)
        .item_queue(TitleKind::Tv, &CuratorId::from(7))
        .await;
    assert_eq!(
        queued.ok(),
        Some(vec![QueueItem {
            part: Some(CuratorId::from(31)),
            stage: Stage::of_queue_state("importPending").unwrap_or(Stage::Downloading),
            stuck: true,
        }])
    );
    assert_eq!(
        asked(&fake),
        [
            api("/queue?page=1&pageSize=200"),
            api("/queue?page=2&pageSize=200")
        ]
    );
}

#[tokio::test]
async fn a_film_in_the_queue_in_a_state_it_does_not_name_is_downloading() {
    let fake = Fake::always(Answer::reply(
        200,
        r#"{"totalRecords":2,"records":[{"movieId":4,"trackedDownloadState":"somethingNew","trackedDownloadStatus":"ok"},{"movieId":5}]}"#,
    ));
    assert_eq!(
        films(&fake)
            .item_queue(TitleKind::Movies, &CuratorId::from(4))
            .await
            .ok(),
        Some(vec![QueueItem {
            part: None,
            stage: Stage::Downloading,
            stuck: false,
        }])
    );
}

#[tokio::test]
async fn the_parts_of_a_series_are_read_in_one_season_or_all() {
    let fake = Fake::always(Answer::reply(
        200,
        r#"[{"id":31,"seasonNumber":1,"episodeNumber":2,"title":"Two","monitored":true,"hasFile":true}]"#,
    ));
    let curator = television(&fake);
    assert_eq!(
        curator
            .item_parts(TitleKind::Tv, &CuratorId::from(7), Some(1))
            .await
            .ok(),
        Some(vec![ItemPart {
            id: CuratorId::from(31),
            season: 1,
            number: 2,
            title: "Two".to_owned(),
            monitored: true,
            has_file: true,
        }])
    );
    assert!(curator
        .item_parts(TitleKind::Tv, &CuratorId::from(7), None)
        .await
        .is_ok());
    assert_eq!(
        asked(&fake),
        [
            api("/episode?seriesId=7&seasonNumber=1"),
            api("/episode?seriesId=7")
        ]
    );
}

#[tokio::test]
async fn a_film_has_no_parts_and_nothing_is_asked_for_them() {
    let fake = Fake::silent();
    assert_eq!(
        films(&fake)
            .item_parts(TitleKind::Movies, &CuratorId::from(4), None)
            .await
            .ok(),
        Some(Vec::new())
    );
    assert!(asked(&fake).is_empty());
}

#[tokio::test]
async fn each_stuck_item_is_named_once_by_its_title() {
    let fake = Fake::always(Answer::reply(
        200,
        r#"{"totalRecords":4,"records":[
            {"trackedDownloadStatus":"warning","trackedDownloadState":"importPending","series":{"title":"Show"}},
            {"trackedDownloadStatus":"Error","series":{"title":"Show"}},
            {"trackedDownloadStatus":"warning","series":{"title":""}},
            {"trackedDownloadStatus":"ok","series":{"title":"Fine"}}
        ]}"#,
    ));
    assert_eq!(
        television(&fake).stuck_items(TitleKind::Tv).await.ok(),
        Some(vec![StuckItem {
            title: "Show".to_owned(),
            stage: Stage::of_queue_state("importPending").unwrap_or(Stage::Downloading),
            queued: None,
            title_id: None,
            release: None,
        }])
    );
    assert_eq!(
        asked(&fake),
        [api(
            "/queue?page=1&pageSize=200&includeSeries=true&includeMovie=true"
        )]
    );
}

#[tokio::test]
async fn a_stuck_item_names_its_queue_entry_its_title_and_the_fingerprint_of_the_guid_it_was_grabbed_by(
) {
    let fake = Fake::by_path(vec![
        (
            "/queue?",
            Answer::reply(
                200,
                r#"{"totalRecords":2,"records":[
                    {"id":51,"seriesId":4,"downloadId":"SABnzbd_nzo_1","trackedDownloadStatus":"warning","series":{"title":"Show"}},
                    {"id":52,"seriesId":5,"downloadId":"","trackedDownloadStatus":"error","series":{"title":"Other"}}
                ]}"#,
            ),
        ),
        (
            "/history?",
            Answer::reply(
                200,
                r#"{"records":[{"sourceTitle":"Show.S01E01","data":{"guid":"https://indexer/details/9?apikey=secret"}}]}"#,
            ),
        ),
    ]);
    assert_eq!(
        television(&fake)
            .stuck_items(TitleKind::Tv)
            .await
            .ok()
            .map(|all| all
                .into_iter()
                .map(|one| (one.queued, one.title_id, one.release))
                .collect::<Vec<_>>()),
        Some(vec![
            (
                Some(CuratorId::from(51)),
                Some(CuratorId::from(4)),
                Some(sha256("https://indexer/details/9?apikey=secret"))
            ),
            (Some(CuratorId::from(52)), Some(CuratorId::from(5)), None)
        ])
    );
    assert_eq!(
        asked(&fake),
        [
            api("/queue?page=1&pageSize=200&includeSeries=true&includeMovie=true"),
            api("/history?page=1&pageSize=1&eventType=1&downloadId=SABnzbd_nzo_1")
        ]
    );
}

#[tokio::test]
async fn a_stuck_item_whose_grab_history_cannot_be_read_is_a_failure() {
    let fake = Fake::by_path(vec![
        (
            "/queue?",
            Answer::reply(
                200,
                r#"{"totalRecords":1,"records":[{"id":51,"downloadId":"x","trackedDownloadStatus":"warning","series":{"title":"Show"}}]}"#,
            ),
        ),
        ("/history?", Answer::reply(500, "")),
    ]);
    assert!(television(&fake).stuck_items(TitleKind::Tv).await.is_err());
}

#[tokio::test]
async fn a_stuck_film_is_named_by_its_movie() {
    let fake = Fake::always(Answer::reply(
        200,
        r#"{"totalRecords":1,"records":[{"trackedDownloadStatus":"error","movie":{"title":"Sintel"}}]}"#,
    ));
    assert_eq!(
        films(&fake)
            .stuck_items(TitleKind::Movies)
            .await
            .ok()
            .map(|all| all.into_iter().map(|one| one.title).collect::<Vec<_>>()),
        Some(vec!["Sintel".to_owned()])
    );
}

#[tokio::test]
async fn what_cannot_be_read_is_a_failure() {
    let fake = Fake::always(Answer::reply(200, "{}"));
    let curator = television(&fake);
    assert!(curator.library(TitleKind::Tv).await.is_err());
    assert!(curator.find_items(TitleKind::Tv, "x").await.is_err());
    assert!(curator
        .item_parts(TitleKind::Tv, &CuratorId::from(7), None)
        .await
        .is_err());
    let fake = Fake::always(Answer::reply(500, ""));
    let curator = television(&fake);
    assert!(curator
        .item_history(TitleKind::Tv, &CuratorId::from(7))
        .await
        .is_err());
    assert!(curator
        .item_queue(TitleKind::Tv, &CuratorId::from(7))
        .await
        .is_err());
    assert!(curator.stuck_items(TitleKind::Tv).await.is_err());
}

#[tokio::test]
async fn the_library_says_whether_a_file_of_each_item_is_on_disk_as_its_upstream_counts_them() {
    let series = r#"[
        {"id":1,"title":"Breaking Bad","statistics":{"episodeFileCount":1,"episodeCount":62}},
        {"id":2,"title":"Sintel","statistics":{"episodeFileCount":0,"episodeCount":1}},
        {"id":3,"title":"Tears of Steel","statistics":null}
    ]"#;
    let movies = r#"[
        {"id":1,"title":"The Matrix","hasFile":true,"statistics":{"movieFileCount":1}},
        {"id":2,"title":"Sintel","hasFile":false,"statistics":{"movieFileCount":0}},
        {"id":3,"title":"Tears of Steel","statistics":{"movieFileCount":1}}
    ]"#;
    let albums = r#"[
        {"id":1,"title":"Kid A","statistics":{"trackFileCount":1,"trackCount":23}},
        {"id":2,"title":"Amnesiac","statistics":{"trackFileCount":0,"trackCount":11}},
        {"id":3,"title":"Hail to the Thief"}
    ]"#;
    let on_disk = |library: Result<Vec<FoundItem>, _>| {
        library
            .ok()
            .map(|all| all.into_iter().map(|one| one.has_file).collect::<Vec<_>>())
    };
    let told = Some(vec![Some(true), Some(false), None]);
    let tv = Fake::always(Answer::reply(200, series));
    assert_eq!(on_disk(television(&tv).library(TitleKind::Tv).await), told);
    let film = Fake::always(Answer::reply(200, movies));
    assert_eq!(on_disk(films(&film).library(TitleKind::Movies).await), told);
    let album = Fake::always(Answer::reply(200, albums));
    assert_eq!(on_disk(music(&album).library(TitleKind::Music).await), told);
}
