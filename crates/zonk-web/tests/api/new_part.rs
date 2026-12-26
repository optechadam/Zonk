//! A new kind of part needs only its driver and a module file. A dimmer that only these tests
//! know has a block of every pattern, and a meter has a unit no built-in part has. Nothing else in
//! Zonk changes for either.

use std::{borrow::Cow::Borrowed, sync::Arc};

use serde_json::{Value as Json, json};
use zonk_board::{Board, HardwareError, MemoryBoard, Output, Place, Sensor};
use zonk_engine::{
    Act, Change, Command, Compare, Do, Field, ForATime, Give, Input, InputKind, Morse, NotYet,
    Param, Past, Pattern, Places, Range, Reading, Remembered, Shown, Slot, Span, Tune, Type, Undo,
    Unit, Units, Value, Watch, When,
};
use zonk_errors::ZonkError;
use zonk_modules::{DRIVERS, Driver, Modules, Part, SocketKind, one_pin};
use zonk_store::Store;
use zonk_web::{
    Access, router,
    testing::{app_with, runner},
};

use crate::bench::{Bench, wait_until};

/// How bright, from 0 to 100.
const LEVEL: Slot = Slot::Input(Input {
    name: Borrowed("level"),
    field: Borrowed("LEVEL"),
    kind: InputKind::Number { start: 50.0 },
});

/// Turns the dimmer to a level, which this pretend one shows by being on or off.
const GLOW: Command = Command {
    name: Borrowed("glow"),
    takes: Borrowed(&[Param {
        kind: Type::Number,
        range: Some(Range {
            least: 0.0,
            most: 100.0,
            past: Past::Quietly,
        }),
        places: Places::Whole,
    }]),
    undo: Some(Undo {
        command: Borrowed("glow"),
        values: Borrowed(&[Value::Number(0.0)]),
    }),
};

/// Whether it is lit, read back from its pin.
const LIT: Field = Field {
    name: Borrowed("lit"),
    kind: Type::Boolean,
    shown: Borrowed(&[]),
    range: None,
};

static DIMMER: Driver = Driver {
    kind: Borrowed("dimmer"),
    socket: SocketKind::Digital,
    readings: Borrowed(&[LIT]),
    commands: Borrowed(&[GLOW]),
    actions: Borrowed(&[
        (
            Borrowed("lit"),
            Pattern::Give(Give {
                field: 0,
                gives: Type::Boolean,
                places: Places::Exact,
            }),
            Borrowed(&[Slot::Socket]),
        ),
        (
            Borrowed("brightness"),
            Pattern::Remembered(Remembered {
                sent_by: Borrowed("glow"),
                gives: Type::Number,
                places: Places::Whole,
                not_yet: NotYet {
                    code: "dimmer_level_unknown",
                    says: "I don't know how bright the dimmer is yet. Turn it up first.",
                },
            }),
            Borrowed(&[Slot::Socket]),
        ),
        (
            Borrowed("when_lit"),
            Pattern::When(When {
                field: 0,
                watch: Watch::TurnsTrue,
            }),
            Borrowed(&[Slot::Socket]),
        ),
        (
            Borrowed("glow"),
            Pattern::Do(Do {
                command: Borrowed("glow"),
            }),
            Borrowed(&[Slot::Socket, LEVEL]),
        ),
        (
            Borrowed("glow_for"),
            Pattern::ForATime(ForATime {
                command: Borrowed("glow"),
            }),
            Borrowed(&[Slot::Socket, LEVEL, Slot::Seconds]),
        ),
        (
            Borrowed("tune"),
            Pattern::Tune(Tune {
                command: Borrowed("glow"),
            }),
            Borrowed(&[Slot::Socket, Slot::Tune]),
        ),
        (
            Borrowed("morse"),
            Pattern::Morse(Morse {
                command: Borrowed("glow"),
                values: Borrowed(&[Value::Number(100.0)]),
            }),
            Borrowed(&[Slot::Socket, Slot::Code]),
        ),
    ]),
    standard: Borrowed(&[]),
    read: |name, table| one_pin("Dimmer", name, table, connect),
};

const MODULE: &str = r#"
schema = 1
id = "dimmer"
name = "dimmer"
sockets = "digital"

[signals]
lamp = { type = "dimmer", pin = 1 }

[[blocks]]
id = "lit"
category = "lights"
text = "dimmer {socket} is lit"
use = "lamp.lit"

[[blocks]]
id = "brightness"
category = "lights"
text = "dimmer {socket} brightness"
use = "lamp.brightness"

[[blocks]]
id = "when_lit"
category = "events"
text = "when dimmer {socket} lights up"
use = "lamp.when_lit"

[[blocks]]
id = "glow"
category = "lights"
text = "dimmer {socket} to {level}"
use = "lamp.glow"

[[blocks]]
id = "glow_for"
category = "lights"
text = "dimmer {socket} to {level} for {seconds} seconds"
use = "lamp.glow_for"

[[blocks]]
id = "tune"
category = "lights"
text = "flash tune {tune} on dimmer {socket}"
use = "lamp.tune"

[[blocks]]
id = "morse"
category = "lights"
text = "flash Morse {code} on dimmer {socket}"
use = "lamp.morse"
"#;

/// Connects the dimmer. Its only setting is its pin, which Zonk reads for it.
fn connect(
    board: &dyn Board,
    place: &Place,
    socket: String,
) -> Result<Box<dyn Part>, HardwareError> {
    let output = board.output(place)?;
    Ok(Box::new(Lit { socket, output }))
}

struct Lit {
    socket: String,
    output: Box<dyn Output>,
}

impl Part for Lit {
    fn socket(&self) -> &str {
        &self.socket
    }

    fn act(&mut self, act: Act) -> Result<(), ZonkError> {
        let level = act.number(0)?;
        Ok(self.output.set(level > 0.0)?)
    }

    fn read(&mut self) -> Result<Reading, ZonkError> {
        Ok(Reading::truth(self.output.is_on()?))
    }

    fn make_safe(&mut self) -> Result<(), HardwareError> {
        self.output.set(false)
    }
}

fn block(kind: &str, id: &str) -> Json {
    json!({ "type": format!("mod:dimmer:{kind}"), "id": id, "fields": { "SOCKET": "D5" } })
}

fn level(kind: &str, id: &str, level: f64) -> Json {
    let mut block = block(kind, id);
    block["inputs"] = json!({ "LEVEL": { "shadow": {
        "type": "zonk_number", "id": format!("{id}_level"), "fields": { "NUM": level },
    } } });
    block
}

fn print(id: &str, what: Json) -> Json {
    json!({ "type": "zonk_print", "id": id, "inputs": { "TEXT": { "block": what } } })
}

fn text(id: &str, text: &str) -> Json {
    json!({ "type": "zonk_text", "id": id, "fields": { "TEXT": text } })
}

/// Puts each block after the one before it, the first on top.
fn stack(blocks: Vec<Json>) -> Json {
    blocks
        .into_iter()
        .rev()
        .reduce(|below, mut above| {
            above["next"] = json!({ "block": below });
            above
        })
        .unwrap()
}

/// A project with every one of the dimmer's blocks. When it starts, it turns the dimmer up and
/// prints its brightness and whether it is lit; it prints when the dimmer lights up; and the
/// timed blocks wait for a message nothing sends, so they are read and checked but never run.
fn project() -> String {
    let mut seconds = level("glow_for", "for", 80.0);
    seconds["inputs"]["SECONDS"] = json!({ "shadow": {
        "type": "zonk_number", "id": "seconds", "fields": { "NUM": 1 },
    } });
    let mut tune = block("tune", "tune");
    tune["fields"]["TUNE"] = json!("song");
    let mut morse = block("morse", "morse");
    morse["fields"]["CODE"] = json!("... ---");
    let started = stack(vec![
        json!({ "type": "zonk_when_started", "id": "started" }),
        level("glow", "glow", 30.0),
        print("print_level", block("brightness", "brightness")),
        print("print_lit", block("lit", "lit")),
    ]);
    let lit = stack(vec![
        block("when_lit", "when_lit"),
        print("print_up", text("up", "lit up")),
    ]);
    let never = stack(vec![
        json!({ "type": "zonk_when_received", "id": "never", "fields": { "MESSAGE": { "id": "m" } } }),
        seconds,
        tune,
        morse,
    ]);
    json!({
        "blocks": { "blocks": [started, lit, never] },
        "variables": [{ "name": "never", "id": "m", "type": "message" }],
        "zonk_tunes": [{ "id": "song", "name": "song", "notes": "C4:1 R:0.5 E4:0.5" }],
    })
    .to_string()
}

/// A bench whose Zonk knows one more driver and its module file than the built-in ones.
fn bench_with(driver: &'static Driver, name: &str, module: &str) -> Bench {
    let folder = tempfile::tempdir().unwrap();
    let board = MemoryBoard::new();
    let store = Arc::new(Store::open(folder.path()).unwrap());
    let drivers = [DRIVERS.as_slice(), &[driver]].concat();
    let file = (name.to_owned(), module.to_owned());
    let modules = Modules::read_with(&drivers, &[file], &board.sockets());
    assert_eq!(modules.problems(), [], "the new driver passes the check");
    let (app, recorder) = app_with(&board, &store, folder.path(), Access::Open, modules).unwrap();
    Bench {
        folder,
        board,
        router: router(Arc::clone(&app)),
        app,
        cookie: String::new(),
        _recorder: recorder,
    }
}

/// The lines a run has printed, in the order of the alphabet.
fn printed(seen: &Json) -> Vec<String> {
    let mut lines: Vec<String> = seen["live"]["console"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| line.as_str().map(String::from))
        .collect();
    lines.sort();
    lines
}

#[tokio::test]
async fn a_new_kind_of_part_needs_only_its_driver_and_a_module_file() {
    let bench = bench_with(&DIMMER, "dimmer.toml", MODULE);

    let blocks = bench.get("/api/blocks").await.json();
    let definition = |id: &str| {
        let kind = format!("mod:dimmer:{id}");
        let mut found = blocks["blocks"].as_array().unwrap().iter();
        found
            .find(|block| block["type"] == kind)
            .unwrap_or_else(|| panic!("no {kind} in /api/blocks"))
            .clone()
    };
    assert_eq!(definition("lit")["output"], "Boolean");
    assert_eq!(definition("brightness")["output"], "Number");
    let event = definition("when_lit");
    assert!(event.get("output").is_none() && event.get("previousStatement").is_none());
    assert!(event.get("nextStatement").is_some(), "{event}");
    for step in ["glow", "glow_for", "tune", "morse"] {
        let step = definition(step);
        assert!(step.get("output").is_none(), "{step}");
        assert!(step.get("previousStatement").is_some(), "{step}");
    }
    assert_eq!(
        definition("glow")["args0"][1],
        json!({ "type": "input_value", "name": "LEVEL", "check": "Number" })
    );

    let id = bench.project("Dimmer", &project()).await;
    let ran = bench
        .post(&format!("/api/projects/{id}/run"), json!({}))
        .await;
    assert_eq!(ran.code(), "ok", "{}", ran.json());
    bench
        .wait_for_seen(&id, |seen| printed(seen) == ["30", "lit up", "true"])
        .await;
    runner(&bench.app)
        .stop_project(
            &id,
            zonk_runner::StoppedBy::Stop,
            &zonk_runner::Caller::Unnamed,
        )
        .unwrap();
    wait_until("the dimmer made safe", async || {
        bench.board.told().last().map(String::as_str) == Some("D5 off")
    })
    .await;
    assert_eq!(bench.board.told(), ["D5 on", "D5 off"]);
    bench.app.app().shut_down().unwrap();
}

/// A level out of 255, which no built-in part offers: 255 for every 100 the meter reads.
const OF_255: Change = Change {
    times: 255.0,
    over: 100.0,
    plus: 0.0,
};

/// What a meter's level is given in. The meter reads percent.
const SHARE: Slot = Slot::Units(Units {
    name: Borrowed("share"),
    field: Borrowed("SHARE"),
    units: Borrowed(&[
        Unit {
            id: Borrowed("percent"),
            shown: Borrowed("percent"),
            change: None,
        },
        Unit {
            id: Borrowed("of_255"),
            shown: Borrowed("out of 255"),
            change: Some(OF_255),
        },
    ]),
});

static METER: Driver = Driver {
    kind: Borrowed("meter"),
    socket: SocketKind::Analog,
    readings: Borrowed(&[Field {
        name: Borrowed("level"),
        kind: Type::Number,
        shown: Borrowed(&[Shown {
            change: None,
            places: Places::Whole,
            unit: Borrowed(""),
            label: None,
        }]),
        range: Some(Span {
            least: 0,
            most: 100,
            rearm: 2,
        }),
    }]),
    commands: Borrowed(&[]),
    actions: Borrowed(&[
        (
            Borrowed("level"),
            Pattern::Give(Give {
                field: 0,
                gives: Type::Number,
                places: Places::Whole,
            }),
            Borrowed(&[Slot::Socket, SHARE]),
        ),
        (
            Borrowed("under"),
            Pattern::When(When {
                field: 0,
                watch: Watch::Passes {
                    compare: Some(Compare::Below),
                    start: 50,
                },
            }),
            Borrowed(&[Slot::Socket, Slot::Limit, SHARE]),
        ),
    ]),
    standard: Borrowed(&[]),
    read: |name, table| one_pin("Meter", name, table, meter),
};

const METER_MODULE: &str = r#"
schema = 1
id = "meter"
name = "meter"
sockets = "analog"

[signals]
dial = { type = "meter", pin = 1 }

[[blocks]]
id = "level"
category = "sensors"
text = "meter {socket} in {share}"
use = "dial.level"

[[blocks]]
id = "under"
category = "events"
text = "when meter {socket} is under {limit} {share}"
use = "dial.under"
"#;

fn meter(board: &dyn Board, place: &Place, socket: String) -> Result<Box<dyn Part>, HardwareError> {
    let sensor = board.analog(place)?;
    Ok(Box::new(Dial { socket, sensor }))
}

struct Dial {
    socket: String,
    sensor: Box<dyn Sensor<f64>>,
}

impl Part for Dial {
    fn socket(&self) -> &str {
        &self.socket
    }

    // A meter has no commands, so nothing is ever sent to it.
    fn act(&mut self, _act: Act) -> Result<(), ZonkError> {
        Ok(())
    }

    fn read(&mut self) -> Result<Reading, ZonkError> {
        let latest = self.sensor.latest()?;
        Ok(latest.map_or(Reading::NotReady, Reading::number))
    }

    fn is_sensor(&self) -> bool {
        true
    }
}

/// An event for the meter going under a limit in a unit, which prints `says`.
fn under(id: &str, limit: f64, share: &str, says: &str) -> Json {
    stack(vec![
        json!({
            "type": "mod:meter:under", "id": id,
            "fields": { "SOCKET": "A0", "LIMIT": limit, "SHARE": share },
        }),
        print(&format!("{id}_print"), text(&format!("{id}_text"), says)),
    ])
}

#[tokio::test]
async fn a_new_part_can_bring_a_unit_no_built_in_part_has() {
    let bench = bench_with(&METER, "meter.toml", METER_MODULE);
    bench.board.set_level("A0", Ok(Some(80.0)));

    let blocks = bench.get("/api/blocks").await.json();
    let mut found = blocks["blocks"].as_array().unwrap().iter();
    let level = found
        .find(|block| block["type"] == "mod:meter:level")
        .expect("the meter's value block");
    assert_eq!(
        level["args0"][1],
        json!({
            "type": "field_dropdown", "name": "SHARE",
            "options": [["percent", "percent"], ["out of 255", "of_255"]],
        }),
        "the menu comes from the driver's units"
    );

    // 80 percent is 204 out of 255. 128 out of 255 is just over 50 percent and 90 out of 255
    // just over 35, so a level of 40 is under the first limit and not the second.
    let started = stack(vec![
        json!({ "type": "zonk_when_started", "id": "started" }),
        print(
            "print_level",
            json!({
                "type": "mod:meter:level", "id": "level",
                "fields": { "SOCKET": "A0", "SHARE": "of_255" },
            }),
        ),
    ]);
    let project = json!({ "blocks": { "blocks": [
        started,
        under("half", 128.0, "of_255", "under 128"),
        under("third", 90.0, "of_255", "under 90"),
        under("plain", 45.0, "percent", "under 45 percent"),
    ] } })
    .to_string();
    let id = bench.project("Meter", &project).await;
    let ran = bench
        .post(&format!("/api/projects/{id}/run"), json!({}))
        .await;
    assert_eq!(ran.code(), "ok", "{}", ran.json());
    bench
        .wait_for_seen(&id, |seen| printed(seen) == ["204"])
        .await;

    bench.board.set_level("A0", Ok(Some(40.0)));
    bench
        .wait_for_seen(&id, |seen| {
            let lines = printed(seen);
            assert!(!lines.contains(&"under 90".to_owned()), "{lines:?}");
            lines == ["204", "under 128", "under 45 percent"]
        })
        .await;

    bench.board.set_level("A0", Ok(Some(30.0)));
    bench
        .wait_for_seen(&id, |seen| {
            printed(seen) == ["204", "under 128", "under 45 percent", "under 90"]
        })
        .await;
    runner(&bench.app)
        .stop_project(
            &id,
            zonk_runner::StoppedBy::Stop,
            &zonk_runner::Caller::Unnamed,
        )
        .unwrap();
    bench.app.app().shut_down().unwrap();
}
