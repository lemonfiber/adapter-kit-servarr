use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_ports::service::{
    CustomFormat, CustomFormats, FormatScore, Matched, Scored, ScoredProfile,
};

use crate::testing::{api, asked, films, music, television};

const FORMATS: &str = r#"[{"id":1,"name":"WEB Tier 01","specifications":[]},{"id":2,"name":"x265","specifications":[]}]"#;

const PROFILES: &str = r#"[{"id":4,"name":"WEB-1080p","minFormatScore":0,"cutoffFormatScore":10000,"formatItems":[{"format":1,"name":"WEB Tier 01","score":1700},{"format":2,"score":-10000}]}]"#;

#[tokio::test]
async fn every_format_and_each_profiles_scores_are_read_by_name() {
    let fake = Fake::by_path(vec![
        ("/customformat", Answer::reply(200, FORMATS)),
        ("/qualityprofile", Answer::reply(200, PROFILES)),
    ]);

    let scored = television(&fake).custom_formats().await;

    assert_eq!(
        scored.ok(),
        Some(Scored {
            formats: vec![
                CustomFormat {
                    id: 1,
                    name: "WEB Tier 01".to_owned(),
                },
                CustomFormat {
                    id: 2,
                    name: "x265".to_owned(),
                },
            ],
            profiles: vec![ScoredProfile {
                id: 4,
                name: "WEB-1080p".to_owned(),
                minimum: 0,
                cutoff: 10_000,
                scores: vec![
                    FormatScore {
                        format: "WEB Tier 01".to_owned(),
                        score: 1_700,
                    },
                    FormatScore {
                        format: "x265".to_owned(),
                        score: -10_000,
                    },
                ],
            }],
        })
    );
    assert_eq!(asked(&fake), [api("/customformat"), api("/qualityprofile")]);
}

#[tokio::test]
async fn a_format_is_removed_by_its_id() {
    let fake = Fake::always(Answer::reply(200, ""));

    let removed = films(&fake).remove_custom_format(7).await;

    assert!(removed.is_ok(), "{removed:?}");
    assert_eq!(asked(&fake), [api("/customformat/7")]);
}

#[tokio::test]
async fn a_release_is_matched_against_the_formats_and_the_profile_of_what_it_parses_as() {
    for (curator, parsed, profile) in [
        (
            "television",
            r#"{"title":"Show.S01E01","customFormats":[{"id":1,"name":"WEB Tier 01"}],"customFormatScore":1700,"series":{"qualityProfileId":4}}"#,
            Some(4),
        ),
        (
            "films",
            r#"{"title":"Film.2024","customFormats":[{"id":1,"name":"WEB Tier 01"}],"movie":{"qualityProfileId":6}}"#,
            Some(6),
        ),
        (
            "television",
            r#"{"title":"Nothing.Held","customFormats":[{"id":1,"name":"WEB Tier 01"}]}"#,
            None,
        ),
    ] {
        let fake = Fake::always(Answer::reply(200, parsed));
        let asking = if curator == "films" {
            films(&fake)
        } else {
            television(&fake)
        };

        let matched = asking.matched("Show S01E01 1080p").await;

        assert_eq!(
            matched.ok(),
            Some(Matched {
                formats: vec!["WEB Tier 01".to_owned()],
                profile,
            }),
            "{parsed}"
        );
        assert_eq!(asked(&fake), [api("/parse?title=Show+S01E01+1080p")]);
    }
}

#[tokio::test]
async fn a_curator_of_music_reads_removes_and_matches_as_the_others_do() {
    let fake = Fake::by_path(vec![
        ("/customformat/3", Answer::reply(200, "")),
        ("/customformat", Answer::reply(200, FORMATS)),
        ("/qualityprofile", Answer::reply(200, PROFILES)),
        (
            "/parse",
            Answer::reply(
                200,
                r#"{"title":"Artist - Album (2024) [FLAC]","customFormats":[{"id":2,"name":"x265"}],"artist":{"qualityProfileId":4}}"#,
            ),
        ),
    ]);
    let curator = music(&fake);

    let scored = curator.custom_formats().await.ok();
    let removed = curator.remove_custom_format(3).await;
    let matched = curator.matched("Artist - Album (2024) [FLAC]").await;

    assert_eq!(scored.map(|scored| scored.profiles.len()), Some(1));
    assert!(removed.is_ok(), "{removed:?}");
    assert_eq!(
        matched.ok(),
        Some(Matched {
            formats: vec!["x265".to_owned()],
            profile: Some(4),
        })
    );
    assert_eq!(
        asked(&fake),
        [
            api("/customformat"),
            api("/qualityprofile"),
            api("/customformat/3"),
            api("/parse?title=Artist+-+Album+%282024%29+%5BFLAC%5D"),
        ]
    );
}
