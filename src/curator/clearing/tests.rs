use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_ports::http::Method;
use lemonfiber_ports::media::Kind;
use lemonfiber_ports::service::{
    Clearing, CuratedFile, CuratorId, DeletedFile, Deletion, EpisodeNumbers,
};
use serde_json::json;

use crate::testing::{api, asked, films, music, sent_body, television};

const EPISODE_FILES: &str = r#"[{"id":31,"path":"/tv/Show/S01E01-E02.mkv","size":2048},{"id":32,"path":"/tv/Show/S02E05.mkv","size":1024}]"#;

const EPISODES: &str = r#"[{"id":5,"seasonNumber":2,"episodeNumber":5,"episodeFileId":32},{"id":2,"seasonNumber":1,"episodeNumber":2,"episodeFileId":31},{"id":1,"seasonNumber":1,"episodeNumber":1,"episodeFileId":31},{"id":3,"seasonNumber":1,"episodeNumber":3,"episodeFileId":0}]"#;

const MOVIE_FILES: &str = r#"[{"id":44,"path":"/movies/Film (2001)/Film.mkv","size":4096}]"#;

fn numbers(pairs: &[(u32, u32)]) -> Vec<EpisodeNumbers> {
    pairs
        .iter()
        .map(|(season, number)| EpisodeNumbers {
            season: *season,
            number: *number,
        })
        .collect()
}

fn ids(numbers: &[i64]) -> Vec<CuratorId> {
    numbers.iter().copied().map(CuratorId::from).collect()
}

fn came_to(answer: Vec<DeletedFile>) -> Vec<(String, Deletion)> {
    answer
        .into_iter()
        .map(|one| (one.id.to_string(), one.came_to))
        .collect()
}

#[tokio::test]
async fn each_file_of_a_series_is_answered_with_the_episodes_it_holds_in_order() {
    let fake = Fake::by_route(vec![
        (
            Method::Get,
            "/episodefile?",
            Answer::reply(200, EPISODE_FILES),
        ),
        (Method::Get, "/episode?", Answer::reply(200, EPISODES)),
    ]);
    let files = television(&fake).files(Kind::Tv, &CuratorId::from(7)).await;
    assert_eq!(
        files.ok(),
        Some(vec![
            CuratedFile {
                id: CuratorId::from(31),
                episodes: numbers(&[(1, 1), (1, 2)]),
                path: "/tv/Show/S01E01-E02.mkv".to_owned(),
                size: 2048,
            },
            CuratedFile {
                id: CuratorId::from(32),
                episodes: numbers(&[(2, 5)]),
                path: "/tv/Show/S02E05.mkv".to_owned(),
                size: 1024,
            },
        ])
    );
    assert_eq!(
        asked(&fake),
        [api("/episodefile?seriesId=7"), api("/episode?seriesId=7")]
    );
}

#[tokio::test]
async fn a_film_is_answered_its_files_and_no_episodes_are_asked_for() {
    let fake = Fake::by_route(vec![(
        Method::Get,
        "/moviefile?",
        Answer::reply(200, MOVIE_FILES),
    )]);
    let files = films(&fake).files(Kind::Movies, &CuratorId::from(9)).await;
    assert_eq!(
        files.ok(),
        Some(vec![CuratedFile {
            id: CuratorId::from(44),
            episodes: Vec::new(),
            path: "/movies/Film (2001)/Film.mkv".to_owned(),
            size: 4096,
        }])
    );
    assert_eq!(asked(&fake), [api("/moviefile?movieId=9")]);
}

#[tokio::test]
async fn a_series_it_does_not_hold_has_no_files_and_its_episodes_are_not_asked_for() {
    let fake = Fake::by_route(vec![
        (Method::Get, "/episodefile?", Answer::reply(404, "{}")),
        (Method::Get, "/system/status", Answer::reply(200, "{}")),
    ]);
    let files = television(&fake).files(Kind::Tv, &CuratorId::from(0)).await;
    assert_eq!(files.ok(), Some(Vec::new()));
    assert_eq!(
        asked(&fake),
        [api("/episodefile?seriesId=0"), api("/system/status")]
    );
}

#[tokio::test]
async fn a_series_holding_no_file_is_not_asked_its_episodes() {
    let fake = Fake::by_route(vec![(
        Method::Get,
        "/episodefile?",
        Answer::reply(200, "[]"),
    )]);
    let files = television(&fake).files(Kind::Tv, &CuratorId::from(7)).await;
    assert_eq!(files.ok(), Some(Vec::new()));
    assert_eq!(asked(&fake), [api("/episodefile?seriesId=7")]);
}

#[tokio::test]
async fn a_curator_of_another_kind_or_an_id_not_its_own_is_refused_before_anything_is_asked() {
    let fake = Fake::by_route(Vec::new());
    assert!(music(&fake)
        .files(Kind::Tv, &CuratorId::from(7))
        .await
        .is_err());
    assert!(films(&fake)
        .delete_files(Kind::Tv, &CuratorId::from(7), &[])
        .await
        .is_err());
    assert!(television(&fake)
        .files(Kind::Tv, &CuratorId::named("seven"))
        .await
        .is_err());
    assert!(television(&fake)
        .delete_files(Kind::Tv, &CuratorId::named("seven"), &[])
        .await
        .is_err());
    assert!(television(&fake)
        .delete_files(Kind::Tv, &CuratorId::from(7), &[CuratorId::named("x")])
        .await
        .is_err());
    assert!(asked(&fake).is_empty());
}

#[tokio::test]
async fn the_named_files_it_holds_are_unmonitored_then_deleted_and_the_rest_are_already_gone() {
    let fake = Fake::by_route(vec![
        (
            Method::Get,
            "/episodefile?",
            Answer::reply(200, EPISODE_FILES),
        ),
        (Method::Get, "/episode?", Answer::reply(200, EPISODES)),
        (Method::Put, "/episode/monitor", Answer::reply(202, "[]")),
        (
            Method::Delete,
            "/episodefile/bulk",
            Answer::reply(200, "{}"),
        ),
    ]);
    let answer = television(&fake)
        .delete_files(Kind::Tv, &CuratorId::from(7), &ids(&[31, 99]))
        .await;
    assert_eq!(
        answer.ok().map(came_to),
        Some(vec![
            ("31".to_owned(), Deletion::Deleted),
            ("99".to_owned(), Deletion::AlreadyGone),
        ])
    );
    let sent = fake.requests();
    assert_eq!(
        sent.iter().map(|one| one.url.clone()).collect::<Vec<_>>(),
        [
            api("/episodefile?seriesId=7"),
            api("/episode?seriesId=7"),
            api("/episode/monitor"),
            api("/episodefile/bulk"),
        ]
    );
    assert_eq!(
        sent_body(sent.get(2).cloned()),
        json!({ "episodeIds": [2, 1], "monitored": false })
    );
    assert_eq!(
        sent_body(sent.get(3).cloned()),
        json!({ "episodeFileIds": [31] })
    );
}

#[tokio::test]
async fn a_film_whose_file_is_deleted_is_unmonitored_and_stays_followed() {
    let fake = Fake::by_route(vec![
        (Method::Get, "/moviefile?", Answer::reply(200, MOVIE_FILES)),
        (Method::Put, "/movie/editor", Answer::reply(202, "[]")),
        (Method::Delete, "/moviefile/bulk", Answer::reply(200, "{}")),
    ]);
    let answer = films(&fake)
        .delete_files(Kind::Movies, &CuratorId::from(9), &ids(&[44]))
        .await;
    assert_eq!(
        answer.ok().map(came_to),
        Some(vec![("44".to_owned(), Deletion::Deleted)])
    );
    let sent = fake.requests();
    assert_eq!(
        sent.iter().map(|one| one.method).collect::<Vec<_>>(),
        [Method::Get, Method::Put, Method::Delete]
    );
    assert_eq!(
        sent_body(sent.get(1).cloned()),
        json!({ "movieIds": [9], "monitored": false })
    );
    assert_eq!(
        sent_body(sent.get(2).cloned()),
        json!({ "movieFileIds": [44] })
    );
}

#[tokio::test]
async fn nothing_is_unmonitored_or_deleted_where_no_named_file_is_held() {
    let fake = Fake::by_route(vec![
        (Method::Get, "/episodefile?", Answer::reply(404, "{}")),
        (Method::Get, "/system/status", Answer::reply(200, "{}")),
    ]);
    let answer = television(&fake)
        .delete_files(Kind::Tv, &CuratorId::from(0), &ids(&[31]))
        .await;
    assert_eq!(
        answer.ok().map(came_to),
        Some(vec![("31".to_owned(), Deletion::AlreadyGone)])
    );
    assert_eq!(
        asked(&fake),
        [api("/episodefile?seriesId=0"), api("/system/status")]
    );
}

#[tokio::test]
async fn a_refused_unmonitoring_deletes_nothing() {
    let fake = Fake::by_route(vec![
        (Method::Get, "/moviefile?", Answer::reply(200, MOVIE_FILES)),
        (Method::Put, "/movie/editor", Answer::reply(500, "{}")),
    ]);
    assert!(films(&fake)
        .delete_files(Kind::Movies, &CuratorId::from(9), &ids(&[44]))
        .await
        .is_err());
    assert!(!asked(&fake).contains(&api("/moviefile/bulk")));
}
