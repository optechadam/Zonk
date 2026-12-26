//! Projects that run when the Pi turns on, and the order that decides who gets the sockets.

use axum::http::StatusCode;
use serde_json::{Value as Json, json};
use zonk_web::testing::{runner, seen, store};

use crate::bench::{Bench, bench, light, project, wait_until};

#[tokio::test]
async fn projects_start_with_the_pi_as_they_last_ran() {
    let bench = bench().await;
    let alarm = bench.project("Alarm", &light()).await;
    let same = bench.project("Same", &light().replace("D16", "D5")).await;
    for id in [&alarm, &same] {
        let path = format!("/api/projects/{id}/run");
        assert_eq!(bench.post(&path, json!({})).await.code(), "ok");
        bench.switch_on(id).await;
    }
    bench.app.app().shut_down().unwrap();
    bench
        .save(&alarm, "a", 1, &light().replace(r#""on""#, r#""off""#))
        .await;
    let before = bench.board.told().len();
    bench.app.app().start_projects();
    let running = runner(&bench.app).running();
    let names: Vec<&str> = running.iter().map(|run| run.name.as_str()).collect();
    assert_eq!(names, ["Alarm", "Same"]);
    // The page can tell that one of them runs an older version.
    let seen = |id: &str| seen(&bench.app, "a", Some(id)).unwrap();
    assert_eq!(seen(&alarm)["project"]["ran_revision"], 1);
    assert_eq!(seen(&alarm)["project"]["revision"], 2);
    assert_eq!(seen(&same)["project"]["ran_revision"], 1);
    bench.app.app().shut_down().unwrap();
    let told = bench.board.told().split_off(before);
    assert!(told.contains(&"D16 on".to_owned()), "{told:?}");
    assert!(told.contains(&"D5 on".to_owned()), "{told:?}");
    let started = || {
        let log = store(&bench.app)
            .log(&project(&same))
            .unwrap()
            .newest(100)
            .unwrap();
        let mut lines = log.iter();
        lines.any(|line| line.text == "Started because the Pi turned on.")
    };
    wait_until("the start in the log", async || started()).await;
}

#[tokio::test]
async fn a_project_that_cannot_start_with_the_pi_says_why() {
    let bench = bench().await;
    let never = bench.project("Never", &light()).await;
    let warning = bench.switch_on(&never).await;
    assert!(warning.as_str().unwrap().starts_with("Press ZONK!"));
    let mut ids = Vec::new();
    for name in ["First", "Second"] {
        let id = bench.project(name, &light()).await;
        let path = format!("/api/projects/{id}/run");
        assert_eq!(bench.post(&path, json!({})).await.code(), "ok");
        bench.app.app().shut_down().unwrap();
        ids.push(id);
    }
    assert_eq!(bench.switch_on(&ids[0]).await, Json::Null);
    let warning = bench.switch_on(&ids[1]).await;
    let first = "First starts first and uses the LED button on D16.";
    assert!(warning.as_str().unwrap().starts_with(first), "{warning}");
    // The one that comes first starts, and hears which one it keeps from starting.
    let blocked =
        "Second also starts with the Pi and needs the LED button on D16, so it won't start.";
    assert_eq!(bench.switch_on(&ids[0]).await, blocked);
    bench.app.app().start_projects();
    assert_eq!(runner(&bench.app).running().len(), 1);
    let problems = bench.get("/api/status").await.json()["problems"].to_string();
    assert!(problems.contains("I couldn't start Never. Press ZONK!"));
    assert!(problems.contains("I couldn't start Second. First is using"));
    let log = store(&bench.app).log(&project(&ids[1])).unwrap();
    let last = log.newest(1).unwrap();
    assert!(last[0].text.starts_with("I couldn't start Second."));
    let off = json!({ "on": false });
    let path = format!("/api/projects/{}/start-with-pi", ids[1]);
    assert_eq!(bench.post(&path, off).await.json()["warning"], Json::Null);
    bench.app.app().shut_down().unwrap();
}

async fn ran_once(bench: &Bench, projects: &[(&str, &str)]) -> Vec<String> {
    let mut ids = Vec::new();
    for (name, workspace) in projects {
        let id = bench.project(name, workspace).await;
        let path = format!("/api/projects/{id}/run");
        assert_eq!(bench.post(&path, json!({})).await.code(), "ok");
        bench.app.app().shut_down().unwrap();
        ids.push(id);
    }
    ids
}

#[tokio::test]
async fn the_start_order_says_which_projects_get_their_sockets() {
    let bench = bench().await;
    let elsewhere = light().replace("D16", "D5");
    let projects = [("A", light()), ("B", light()), ("C", elsewhere)];
    let named: Vec<(&str, &str)> = projects
        .iter()
        .map(|(name, blocks)| (*name, blocks.as_str()))
        .collect();
    let ids = ran_once(&bench, &named).await;
    assert_eq!(bench.get("/api/starts").await.json(), json!([]));
    for id in &ids {
        bench.switch_on(id).await;
    }
    let problems = |starts: &Json| -> Vec<(String, Json)> {
        let list = starts.as_array().unwrap().iter();
        list.map(|start| {
            (
                start["name"].as_str().unwrap().to_owned(),
                start["problem"].clone(),
            )
        })
        .collect()
    };
    let starts = bench.get("/api/starts").await.json();
    let first = "A starts first and uses the LED button on D16. Only one of them can have it.";
    assert_eq!(
        problems(&starts),
        [
            ("A".into(), Json::Null),
            ("B".into(), first.into()),
            ("C".into(), Json::Null)
        ]
    );
    assert_eq!(starts[0]["id"], ids[0].as_str());
    let order = json!({ "ids": [ids[1], ids[0], ids[2]] });
    let reordered = bench.post("/api/starts", order).await.json();
    let now_first = "B starts first and uses the LED button on D16. Only one of them can have it.";
    assert_eq!(
        problems(&reordered),
        [
            ("B".into(), Json::Null),
            ("A".into(), now_first.into()),
            ("C".into(), Json::Null)
        ]
    );
    assert_eq!(bench.get("/api/starts").await.json(), reordered);
    bench.app.app().start_projects();
    let running: Vec<String> = runner(&bench.app)
        .running()
        .into_iter()
        .map(|run| run.project)
        .collect();
    assert_eq!(running.len(), 2);
    assert!(
        running.contains(&ids[1]) && running.contains(&ids[2]),
        "{running:?}"
    );
    bench.app.app().shut_down().unwrap();
}

#[tokio::test]
async fn a_start_order_from_an_old_list_changes_nothing() {
    let bench = bench().await;
    let ids = ran_once(&bench, &[("A", &light()), ("B", &light())]).await;
    for id in &ids {
        bench.switch_on(id).await;
    }
    let before = bench.get("/api/starts").await.json();
    for order in [
        json!([ids[1]]),
        json!([ids[1], ids[0], "x"]),
        json!([ids[0], ids[0]]),
    ] {
        let reply = bench.post("/api/starts", json!({ "ids": order })).await;
        assert_eq!(
            (reply.code().as_str(), reply.status),
            ("starts_changed", StatusCode::CONFLICT)
        );
        assert!(
            reply.json()["message"]
                .as_str()
                .unwrap()
                .contains("another page")
        );
    }
    assert_eq!(bench.get("/api/starts").await.json(), before);
    let broken = bench.post("/api/starts", json!({ "order": [] })).await;
    assert_eq!(broken.code(), "bad_request");
}

#[tokio::test]
async fn pressing_zonk_says_if_a_start_with_the_pi_would_clash() {
    let bench = bench().await;
    let ids = ran_once(&bench, &[("Doorbell", &light()), ("Alarm", &light())]).await;
    let run = |id: &str| format!("/api/projects/{id}/run");
    // Not set to start with the Pi, so nothing to say.
    let reply = bench.post(&run(&ids[1]), json!({})).await.json();
    assert_eq!(
        (&reply["warning"], &reply["clash"]),
        (&Json::Null, &json!(false))
    );
    assert!(reply["run"].is_number());
    bench.app.app().shut_down().unwrap();
    for id in &ids {
        bench.switch_on(id).await;
    }
    let reply = bench.post(&run(&ids[1]), json!({})).await.json();
    let first =
        "Doorbell starts first and uses the LED button on D16. Only one of them can have it.";
    assert_eq!(
        (&reply["warning"], &reply["clash"]),
        (&json!(first), &json!(true))
    );
    bench.app.app().shut_down().unwrap();
    let reply = bench.post(&run(&ids[0]), json!({})).await.json();
    let blocked =
        "Alarm also starts with the Pi and needs the LED button on D16, so it won't start.";
    assert_eq!(
        (&reply["warning"], &reply["clash"]),
        (&json!(blocked), &json!(true))
    );
    bench.app.app().shut_down().unwrap();
    // Once the alarm uses another socket, both can start.
    let alarm = store(&bench.app).get(&project(&ids[1])).unwrap();
    let moved = light().replace("D16", "D5");
    assert_eq!(
        bench
            .save(&ids[1], "page", alarm.revision, &moved)
            .await
            .code(),
        "ok"
    );
    let reply = bench.post(&run(&ids[1]), json!({})).await.json();
    assert_eq!(
        (&reply["warning"], &reply["clash"]),
        (&Json::Null, &json!(false))
    );
    bench.app.app().shut_down().unwrap();
    let never = bench.project("Never", &light()).await;
    let switched = bench
        .post(
            &format!("/api/projects/{never}/start-with-pi"),
            json!({ "on": true }),
        )
        .await;
    assert_eq!(switched.json()["clash"], false);
    assert!(
        switched.json()["warning"]
            .as_str()
            .unwrap()
            .starts_with("Press ZONK!")
    );
}

#[tokio::test]
async fn a_start_with_a_broken_project_says_why() {
    let bench = bench().await;
    let ids = ran_once(&bench, &[("Broken", &light())]).await;
    bench.switch_on(&ids[0]).await;
    // The version that ran is changed by hand to name a socket this board doesn't have.
    let mut folders = vec![bench.folder.path().to_owned()];
    let mut changed = 0;
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .parent()
                .is_some_and(|parent| parent.ends_with("checkpoints"))
            {
                let text = std::fs::read_to_string(&path).unwrap();
                std::fs::write(&path, text.replace("D16", "D99")).unwrap();
                changed += 1;
            }
        }
    }
    assert_eq!(changed, 1);
    let starts = bench.get("/api/starts").await.json();
    assert!(
        starts[0]["problem"].as_str().unwrap().contains("D99"),
        "{starts}"
    );
}

#[tokio::test]
async fn projects_that_were_not_started_on_purpose_are_named() {
    let bench = bench().await;
    let problems = async || bench.get("/api/status").await.json()["problems"].to_string();
    bench.app.app().skip_projects();
    assert!(!problems().await.contains("by surprise"));
    for name in ["A", "B", "C"] {
        let id = bench.project(name, "{}").await;
        bench.switch_on(&id).await;
        bench.app.app().skip_projects();
    }
    let problems = problems().await;
    for names in ["start A.", "start A and B.", "start A, B and C."] {
        assert!(problems.contains(names), "{names} in {problems}");
    }
    assert!(runner(&bench.app).running().is_empty() && bench.app.app().is_well());
}
