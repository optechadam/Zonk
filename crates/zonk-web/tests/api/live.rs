//! The live view a page keeps open.

use std::{
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    time::Duration,
};

use serde_json::{Value as Json, json};
use zonk_web::{
    serve,
    testing::{looks, seen},
};

use crate::bench::{bench, light};

#[tokio::test]
async fn a_live_page_sees_the_project_run() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{
        connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    let bench = bench().await;
    let id = bench.project("Alarm", &light()).await;
    bench
        .post(&format!("/api/projects/{id}/open"), json!({ "page": "a" }))
        .await;
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let (ready, address) = tokio::sync::oneshot::channel();
    let app = Arc::clone(&bench.app);
    let server = tokio::spawn(serve(
        app,
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        0,
        |address| ready.send(address).unwrap(),
        async { drop(stopped.await) },
    ));
    let address = address.await.unwrap();
    let connect = async |origin: String| {
        let url = format!("ws://{address}/api/live?page=a");
        let mut request = url.into_client_request().unwrap();
        request
            .headers_mut()
            .insert("origin", origin.parse().unwrap());
        request
            .headers_mut()
            .insert("cookie", bench.cookie.parse().unwrap());
        connect_async(request).await
    };
    assert!(connect("http://evil.example".into()).await.is_err());
    let (mut page, _) = connect(format!("http://{address}")).await.unwrap();
    type Page = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;
    let wait_for = async |page: &mut Page, open: Option<&str>, wanted: &dyn Fn(&Json) -> bool| {
        let says = json!({ "kind": "watching", "project": open }).to_string();
        page.send(Message::Text(says.into())).await.unwrap();
        loop {
            let next = tokio::time::timeout(Duration::from_secs(5), page.next()).await;
            let text = next.unwrap().unwrap().unwrap().into_text().unwrap();
            let seen: Json = serde_json::from_str(&text).unwrap();
            if wanted(&seen) {
                return seen;
            }
        }
    };
    let first = wait_for(&mut page, None, &|_| true).await;
    assert_eq!(
        first,
        json!({ "kind": "seen", "version": 1, "running": [], "asked": null, "project": null })
    );
    // A kind of message from a newer page is left alone, and the connection stays.
    let newer = json!({ "kind": "wave", "at": "everyone" }).to_string();
    page.send(Message::Text(newer.into())).await.unwrap();
    let gone = wait_for(&mut page, Some("gone"), &|seen| seen["asked"] == "gone").await;
    assert_eq!(gone["kind"], "seen");
    assert!(gone.get("version").is_none(), "only the first says it");
    assert_eq!(gone["project"], Json::Null);
    let before = wait_for(&mut page, Some(&id), &|seen| !seen["project"].is_null()).await;
    assert_eq!(before["asked"], json!(id));
    assert_eq!(before["project"]["editor"], "you");
    assert!(before["project"]["live"].is_null());
    // While nothing changes, nothing is looked at, and the page hears nothing until it is time
    // to say the Pi is there.
    let looks = || looks(&bench.app);
    let looked = looks();
    let quiet = tokio::time::timeout(Duration::from_millis(1_500), page.next()).await;
    assert!(quiet.is_err(), "an idle page got {quiet:?}");
    assert_eq!(looks(), looked, "an idle page was looked at");
    // A change made elsewhere reaches it without it asking.
    bench
        .post(
            &format!("/api/projects/{id}/name"),
            json!({ "page": "a", "name": "Bell" }),
        )
        .await;
    // On a busy machine the message that says the Pi is there may be on its way already, with
    // the old name, so the page reads until the new name comes. It never asks.
    let renamed = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let text = page.next().await.unwrap().unwrap().into_text().unwrap();
            let seen: Json = serde_json::from_str(&text).unwrap();
            if seen["project"]["name"] == "Bell" {
                return seen;
            }
            assert_eq!(seen["project"]["name"], "Alarm");
        }
    });
    assert_eq!(renamed.await.unwrap()["asked"], json!(id));
    bench
        .post(&format!("/api/projects/{id}/run"), json!({}))
        .await;
    let keeping = wait_for(&mut page, Some(&id), &|seen| {
        seen["project"]["live"]["phase"] == "keeping_on"
    });
    let keeping = keeping.await;
    assert_eq!(keeping["project"]["ran_revision"], 1);
    assert_eq!(keeping["running"][0]["name"], "Bell");
    assert_eq!(keeping["running"][0]["uses"][0]["socket"], "D16");
    // What another project prints is nothing this page shows, so it doesn't look again.
    let chatty = json!({ "blocks": { "blocks": [{
        "type": "zonk_when_started", "id": "top", "next": { "block": {
            "type": "zonk_forever", "id": "loop", "inputs": { "DO": { "block": {
                "type": "zonk_print", "id": "print", "inputs": { "TEXT": { "block": {
                    "type": "zonk_text", "id": "t", "fields": { "TEXT": "hi" },
                } } },
                "next": { "block": {
                    "type": "zonk_wait", "id": "wait", "inputs": { "SECONDS": { "shadow": {
                        "type": "zonk_number", "id": "n", "fields": { "NUM": 0.01 },
                    } } },
                } },
            } } },
        } },
    }] } });
    let other = bench.project("Chatty", &chatty.to_string()).await;
    let ran = bench
        .post(&format!("/api/projects/{other}/run"), json!({}))
        .await;
    let run = ran.json()["run"].clone();
    let both = wait_for(&mut page, Some(&id), &|seen| {
        seen["running"][1]["phase"] == "running"
    });
    assert_eq!(both.await["running"][1]["name"], "Chatty");
    let printed =
        || seen(&bench.app, "b", Some(&other)).unwrap()["project"]["live"]["printed"].clone();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (looked, printed_before) = (looks(), printed().as_u64().unwrap());
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (looked_since, printed_since) = (
        looks() - looked,
        printed().as_u64().unwrap() - printed_before,
    );
    assert!(printed_since > 20, "it printed {printed_since} lines");
    // One look every three seconds says the Pi is still there, and this test's own two looks
    // at what was printed count too.
    assert!(
        looked_since <= 3,
        "{looked_since} looks for another project's lines"
    );
    // A line in another project's log is nothing this page shows either.
    let line = |text: &str| zonk_store::Entry {
        seconds: 1.0,
        when: zonk_store::Stamp::default(),
        kind: zonk_store::EntryKind::Wrote,
        text: text.into(),
        detail: None,
        block: None,
    };
    let store = zonk_web::testing::store(&bench.app);
    let looked = looks();
    for _line in 0..20 {
        store.hold(&other.parse().unwrap(), line("tick"));
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    let looked_since = looks() - looked;
    assert!(
        looked_since <= 1,
        "{looked_since} looks for another project's log"
    );
    // A line in its own log does reach it.
    let lines = seen(&bench.app, "b", Some(&id)).unwrap()["project"]["log_lines"]
        .as_u64()
        .unwrap();
    store.hold(&id.parse().unwrap(), line("mine"));
    let more = |seen: &Json| seen["project"]["log_lines"].as_u64() > Some(lines);
    let heard = wait_for(&mut page, Some(&id), &more).await;
    assert_eq!(heard["project"]["log_lines"], lines + 1);
    bench
        .post(&format!("/api/runs/{run}/stop"), json!({}))
        .await;
    let one = wait_for(&mut page, Some(&id), &|seen| {
        seen["running"]
            .as_array()
            .is_some_and(|running| running.len() == 1)
    });
    assert_eq!(one.await["running"][0]["name"], "Bell");
    bench.app.app().shut_down().unwrap();
    let after = wait_for(&mut page, Some(&id), &|seen| seen["running"] == json!([])).await;
    assert_eq!(after["project"]["live"]["phase"], "stopped");
    // Nonsense ends the connection.
    page.send(Message::Text("what?".into())).await.unwrap();
    let end = async { while let Some(Ok(_)) = page.next().await {} };
    tokio::time::timeout(Duration::from_secs(5), end)
        .await
        .unwrap();
    drop(stop);
    assert_eq!(server.await.unwrap(), Ok(()));
}
