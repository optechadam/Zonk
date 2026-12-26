//! Teachers' pathways, listed beside the Zonk guide and given one at a time.

use std::sync::Arc;

use axum::http::StatusCode;
use serde_json::{Value as Json, json};
use zonk_board::MemoryBoard;
use zonk_store::Store;
use zonk_web::{Access, PathwayFiles, router, testing::app_with_pathways};

use crate::bench::Bench;

/// A pathway with these notes, by path and text.
fn pathway(id: &str, notes: &[(&str, &str)]) -> PathwayFiles {
    PathwayFiles {
        id: id.into(),
        notes: notes
            .iter()
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect(),
        pictures: Vec::new(),
        projects: Vec::new(),
    }
}

/// A pathway with two tabs, a block sample, and a link to no lesson.
fn club_week() -> PathwayFiles {
    pathway(
        "2 Club week",
        &[
            (
                "Pathway.md",
                "---\ntitle: Our club week\nauthor: Ms Lee\nlicense: CC BY-SA 4.0\nmodules: [buzzer, rocket_engine]\n---\nFive days of Zonk.\n",
            ),
            ("1 Day one/Day one.md", "Lights and buttons.\n"),
            (
                "1 Day one/1 Lights.md",
                "```zonk\nwhen started\n  wait [1] seconds\n```\n\nThen [[Loops]] and [[Loop]].\n",
            ),
            ("2 Day two/1 Loops.md", "Loops go round.\n"),
        ],
    )
}

/// A short pathway whose ID comes first.
fn taster() -> PathwayFiles {
    pathway(
        "1 Taster",
        &[
            ("Pathway.md", "---\ntitle: A taster\n---\n"),
            ("Try it/Blink.md", "Blink a light.\n"),
        ],
    )
}

/// A server for a Pi with these pathways, open to anyone.
fn bench(pathways: Vec<PathwayFiles>) -> Bench {
    let folder = tempfile::tempdir().unwrap();
    let board = MemoryBoard::new();
    let store = Arc::new(Store::open(folder.path()).unwrap());
    let (app, recorder) =
        app_with_pathways(&board, &store, folder.path(), Access::Open, pathways).unwrap();
    Bench {
        folder,
        board,
        router: router(Arc::clone(&app)),
        app,
        cookie: "none=0".into(),
        _recorder: recorder,
    }
}

const GUIDE: &str = r#"{"id":null,"title":"Zonk guide","author":null,"license":null,"modules":[],"missing":[],"tabs":[]}"#;

#[tokio::test]
async fn with_no_pathways_the_list_has_only_the_zonk_guide() {
    let bench = bench(Vec::new());
    let reply = bench.get("/api/pathways").await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.headers["content-type"], "application/json");
    let guide: Json = serde_json::from_str(GUIDE).unwrap();
    assert_eq!(reply.json(), json!([guide]));
    assert_eq!(bench.get("/api/status").await.json()["problems"], json!([]));
}

#[tokio::test]
async fn the_list_has_the_zonk_guide_then_each_pathway_in_order() {
    let bench = bench(vec![club_week(), taster()]);
    let list = bench.get("/api/pathways").await.json();
    let guide: Json = serde_json::from_str(GUIDE).unwrap();
    assert_eq!(
        list,
        json!([
            guide,
            {
                "id": "1 Taster", "slug": "1-taster", "title": "A taster",
                "author": null, "license": null, "modules": [], "missing": [],
                "tabs": ["Try it"],
            },
            {
                "id": "2 Club week", "slug": "2-club-week", "title": "Our club week",
                "author": "Ms Lee", "license": "CC BY-SA 4.0",
                "modules": ["buzzer", "rocket_engine"], "missing": ["rocket_engine"],
                "tabs": ["Day one", "Day two"],
            },
        ])
    );
}

#[tokio::test]
async fn a_pathway_gives_its_tabs_with_their_lessons() {
    let bench = bench(vec![club_week()]);
    let week = bench.get("/api/pathways/2%20Club%20week").await;
    assert_eq!(week.status, StatusCode::OK);
    assert_eq!(week.headers["content-type"], "application/json");
    let week = week.json();
    assert_eq!(week["title"], "Our club week");
    assert_eq!(week["intro"], "<p>Five days of Zonk.</p>\n");
    assert_eq!(week["missing"], json!(["rocket_engine"]));
    let tabs = week["tabs"].as_array().unwrap();
    assert_eq!(tabs.len(), 2);
    assert_eq!(tabs[0]["slug"], "day-one");
    assert_eq!(tabs[0]["title"], "Day one");
    assert_eq!(tabs[0]["intro"], "<p>Lights and buttons.</p>\n");
    assert_eq!(tabs[1]["intro"], "");
    let lights = &tabs[0]["lessons"][0];
    assert_eq!(lights["slug"], "lights");
    assert_eq!(lights["title"], "Lights");
    let html = lights["html"].as_str().unwrap();
    assert!(
        html.starts_with("<figure class=\"lesson-blocks\""),
        "{html}"
    );
    assert!(
        html.contains("Then <a href=\"#2-club-week/day-two/loops\">Loops</a> and Loop."),
        "{html}"
    );
    assert_eq!(
        tabs[1]["lessons"],
        json!([{"slug": "loops", "title": "Loops", "html": "<p>Loops go round.</p>\n"}])
    );
}

#[tokio::test]
async fn an_unknown_pathway_is_not_found() {
    let bench = bench(vec![taster()]);
    let reply = bench.get("/api/pathways/Nowhere").await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(reply.code(), "no_pathway");
    assert_eq!(
        reply.json()["message"],
        "This Pi has no pathway called Nowhere. Refresh the page to see the ones it has."
    );
}

#[tokio::test]
async fn a_pathway_that_cannot_be_read_is_left_out_and_the_status_page_says_why() {
    let broken = pathway("Broken", &[("Day/Lesson.md", "Words.\n")]);
    let twin = pathway(
        "2-club-week",
        &[
            ("Pathway.md", "---\ntitle: Twin\n---\n"),
            ("Day/Lesson.md", "Words.\n"),
        ],
    );
    let bench = bench(vec![club_week(), broken, twin, taster()]);
    let list = bench.get("/api/pathways").await.json();
    let ids: Vec<&Json> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|item| &item["id"])
        .collect();
    assert_eq!(
        ids,
        [&Json::Null, &json!("1 Taster"), &json!("2 Club week")]
    );
    assert_eq!(bench.get("/api/pathways/Broken").await.code(), "no_pathway");
    assert_eq!(
        bench.get("/api/pathways/2-club-week").await.code(),
        "no_pathway"
    );
    let status = bench.get("/api/status").await.json();
    let problems: Vec<(&str, &str)> = status["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| {
            let message = problem["message"].as_str().unwrap();
            let detail = problem["detail"].as_str().unwrap();
            (message, detail.split(' ').next().unwrap())
        })
        .collect();
    assert_eq!(
        problems,
        [
            (
                "In the pathway 2 Club week, 1 Day one/1 Lights.md, line 6: the link [[Loop]] goes to no lesson.",
                "pathway_note",
            ),
            (
                "I left out the pathway 2-club-week, because 2 Club week makes the same lesson addresses. Rename one of them.",
                "pathway_same_name",
            ),
            (
                "I left out the pathway Broken: there is no Pathway.md at the top of the pathway.",
                "pathway_unreadable",
            ),
        ]
    );
}

#[tokio::test]
async fn a_picture_is_served_from_its_pathway_and_an_svg_only_as_an_image() {
    let mut week = taster();
    week.notes.push((
        "Try it/Door.md".into(),
        "![[doorbell.png]] ![[wiring.svg]]\n".into(),
    ));
    week.pictures = vec![
        ("pictures/doorbell.png".into(), b"PNG picture".to_vec()),
        (
            "pictures/wiring.svg".into(),
            b"<svg><script>alert(1)</script></svg>".to_vec(),
        ),
        ("pictures/film.gif".into(), b"GIF89a".to_vec()),
    ];
    let bench = bench(vec![week]);
    let lesson =
        bench.get("/api/pathways/1%20Taster").await.json()["tabs"][0]["lessons"][1]["html"].clone();
    let address = "/api/pathways/1%20Taster/pictures/pictures/doorbell.png";
    assert!(lesson.as_str().unwrap().contains(address), "{lesson}");
    let png = bench.get(address).await;
    assert_eq!(png.status, StatusCode::OK);
    assert_eq!(png.headers["content-type"], "image/png");
    assert_eq!(png.text.as_bytes(), b"PNG picture".as_slice());
    let svg = bench
        .get("/api/pathways/1%20Taster/pictures/pictures/wiring.svg")
        .await;
    assert_eq!(svg.headers["content-type"], "image/svg+xml");
    assert_eq!(
        svg.headers["content-security-policy"],
        "default-src 'none'; style-src 'unsafe-inline'; sandbox"
    );
    assert_eq!(svg.headers["x-content-type-options"], "nosniff");
    // Everything else keeps the pages' own policy.
    let list = bench.get("/api/pathways").await;
    assert!(
        list.headers["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("script-src 'self'")
    );
    for missing in [
        "/api/pathways/1%20Taster/pictures/pictures/film.gif",
        "/api/pathways/1%20Taster/pictures/nowhere.png",
        "/api/pathways/Nowhere/pictures/pictures/doorbell.png",
    ] {
        let reply = bench.get(missing).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{missing}");
        assert_eq!(reply.code(), "no_picture", "{missing}");
    }
}

#[tokio::test]
async fn a_lesson_s_starter_project_is_given_as_blocks_to_make_a_project_from() {
    let mut week = taster();
    week.notes.push((
        "Try it/Door.md".into(),
        "---\nstarter: Doorbell.json\n---\nMake a doorbell.\n".into(),
    ));
    week.notes.push((
        "Try it/Lost.md".into(),
        "---\nstarter: Lost.json\n---\nWords.\n".into(),
    ));
    week.projects = vec![
        (
            "starters/Doorbell.json".into(),
            r#"{"format":2,"workspace":{"variables":[{"name":"rings","id":"v1"}]}}"#.into(),
        ),
        ("starters/Broken.json".into(), "{".into()),
    ];
    let bench = bench(vec![week]);
    let lessons = bench.get("/api/pathways/1%20Taster").await.json()["tabs"][0]["lessons"].clone();
    let address = "/api/pathways/1%20Taster/projects/starters/Doorbell.json";
    assert_eq!(lessons[1]["starter"], address);
    for plain in [&lessons[0], &lessons[2]] {
        assert!(plain.get("starter").is_none(), "{plain}");
    }
    let blocks = bench.get(address).await;
    assert_eq!(blocks.status, StatusCode::OK);
    assert_eq!(blocks.headers["content-type"], "application/json");
    assert_eq!(
        blocks.json(),
        json!({ "variables": [{ "name": "rings", "id": "v1" }] })
    );
    // The page makes the project with them, as it makes any new project.
    let made = bench
        .post(
            "/api/projects",
            json!({ "name": "Door", "workspace": blocks.json() }),
        )
        .await;
    assert_eq!(made.status, StatusCode::OK);
    assert_eq!(made.json()["name"], "Door");
    // The one that isn't there is on the status page, and neither it nor a broken one is given.
    let status = bench.get("/api/status").await.text;
    assert!(
        status.contains("the starter project Lost.json isn't in the pathway"),
        "{status}"
    );
    for missing in [
        "/api/pathways/1%20Taster/projects/starters/Broken.json",
        "/api/pathways/1%20Taster/projects/Doorbell.json",
        "/api/pathways/Nowhere/projects/starters/Doorbell.json",
    ] {
        let reply = bench.get(missing).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{missing}");
        assert_eq!(reply.code(), "no_starter", "{missing}");
    }
}

#[tokio::test]
async fn a_project_saved_to_a_file_is_read_as_a_starter_project() {
    // A teacher builds the project on one Pi and saves it to a file.
    let first = bench(Vec::new());
    let blocks = json!({ "blocks": { "blocks": [{ "type": "zonk_when_started", "id": "top" }] } });
    let made = first
        .post(
            "/api/projects",
            json!({ "name": "Doorbell", "workspace": blocks }),
        )
        .await
        .json();
    let id = made["id"].as_str().unwrap();
    let file = first.get(&format!("/api/projects/{id}/file")).await.text;
    // The file goes in a pathway, and a lesson starts from it.
    let mut week = taster();
    week.notes.push((
        "Try it/Door.md".into(),
        "---\nstarter: Doorbell\n---\nMake a doorbell.\n".into(),
    ));
    week.projects = vec![("starters/Doorbell.json".into(), file)];
    let second = bench(vec![week]);
    let lessons = second.get("/api/pathways/1%20Taster").await.json()["tabs"][0]["lessons"].clone();
    let address = lessons[1]["starter"].as_str().unwrap().to_owned();
    assert_eq!(second.get(&address).await.json(), blocks);
    assert!(!second.get("/api/status").await.text.contains("starter"));
}
