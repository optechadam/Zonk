//! A new kind of part needs only its driver and a module file. This one, a dimmer that only this
//! test knows, has a block of every pattern, and nothing else in Zonk changes for it.

use std::sync::Arc;

use serde_json::{Value as Json, json};
use zonk_board::{Board, HardwareError, MemoryBoard, Output, Place, Wire};
use zonk_engine::{
    Act, Command, Do, Field, ForATime, Give, Input, InputKind, Morse, NotYet, Param, Past, Pattern,
    Places, Range, Reading, Remembered, Slot, Tune, Type, Undo, Value, Watch, When,
};
use zonk_errors::ZonkError;
use zonk_modules::{DRIVERS, Driver, Fault, Modules, Part, Signal, SocketKind};
use zonk_store::Store;
use zonk_web::{
    Access, router,
    testing::{app_with, runner},
};

use crate::bench::{Bench, wait_until};

/// How bright, from 0 to 100.
const LEVEL: Slot = Slot::Input(Input {
    name: "level",
    field: "LEVEL",
    kind: InputKind::Number { start: 50.0 },
});

/// Turns the dimmer to a level, which this pretend one shows by being on or off.
const GLOW: Command = Command {
    name: "glow",
    takes: &[Param {
        kind: Type::Number,
        range: Some(Range {
            least: 0.0,
            most: 100.0,
            past: Past::Quietly,
        }),
        places: Places::Whole,
    }],
    undo: Some(Undo {
        command: "glow",
        values: &[Value::Number(0.0)],
    }),
};

/// Whether it is lit, read back from its pin.
const LIT: Field = Field {
    name: "lit",
    kind: Type::Boolean,
    shown: &[],
    range: None,
};

static DIMMER: Driver = Driver {
    kind: "dimmer",
    socket: SocketKind::Digital,
    readings: &[LIT],
    commands: &[GLOW],
    actions: &[
        (
            "lit",
            Pattern::Give(Give {
                field: 0,
                gives: Type::Boolean,
                changed_by: None,
                places: Places::Exact,
            }),
            &[Slot::Socket],
        ),
        (
            "brightness",
            Pattern::Remembered(Remembered {
                sent_by: "glow",
                gives: Type::Number,
                places: Places::Whole,
                not_yet: NotYet {
                    code: "dimmer_level_unknown",
                    says: "I don't know how bright the dimmer is yet. Turn it up first.",
                },
            }),
            &[Slot::Socket],
        ),
        (
            "when_lit",
            Pattern::When(When {
                field: 0,
                watch: Watch::TurnsTrue,
            }),
            &[Slot::Socket],
        ),
        (
            "glow",
            Pattern::Do(Do { command: "glow" }),
            &[Slot::Socket, LEVEL],
        ),
        (
            "glow_for",
            Pattern::ForATime(ForATime { command: "glow" }),
            &[Slot::Socket, LEVEL, Slot::Seconds],
        ),
        (
            "tune",
            Pattern::Tune(Tune { command: "glow" }),
            &[Slot::Socket, Slot::Tune],
        ),
        (
            "morse",
            Pattern::Morse(Morse {
                command: "glow",
                values: &[Value::Number(100.0)],
            }),
            &[Slot::Socket, Slot::Code],
        ),
    ],
    standard: &[],
    read: read_dimmer,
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

fn read_dimmer(name: &str, mut settings: toml::Table) -> Result<Box<dyn Signal>, Fault> {
    match settings.remove("pin") {
        Some(toml::Value::Integer(1)) if settings.is_empty() => Ok(Box::new(Lamp)),
        _ => Err(Fault::NotToml(format!("signal {name}: pin must be 1"))),
    }
}

#[derive(Debug)]
struct Lamp;

impl Signal for Lamp {
    fn wire(&self) -> Wire {
        Wire::First
    }

    fn connect(
        &self,
        board: &dyn Board,
        place: &Place,
        socket: String,
    ) -> Result<Box<dyn Part>, HardwareError> {
        let output = board.output(place)?;
        Ok(Box::new(Lit { socket, output }))
    }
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

#[tokio::test]
async fn a_new_kind_of_part_needs_only_its_driver_and_a_module_file() {
    let folder = tempfile::tempdir().unwrap();
    let board = MemoryBoard::new();
    let store = Arc::new(Store::open(folder.path()).unwrap());
    let drivers = [DRIVERS.as_slice(), &[&DIMMER]].concat();
    let file = ("dimmer.toml".to_owned(), MODULE.to_owned());
    let modules = Modules::read_with(&drivers, &[file], &board.sockets());
    assert_eq!(
        modules.problems(),
        [],
        "the dimmer's driver passes the check"
    );
    let (app, recorder) = app_with(&board, &store, folder.path(), Access::Open, modules).unwrap();
    let bench = Bench {
        folder,
        board,
        router: router(Arc::clone(&app)),
        app,
        cookie: String::new(),
        _recorder: recorder,
    };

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
    let printed = |seen: &Json| {
        let mut lines: Vec<String> = seen["live"]["console"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|line| line.as_str().map(String::from))
            .collect();
        lines.sort();
        lines
    };
    bench
        .wait_for_seen(&id, |seen| printed(seen) == ["30", "lit up", "true"])
        .await;
    runner(&bench.app)
        .stop_project(&id, zonk_runner::StoppedBy::Stop)
        .unwrap();
    wait_until("the dimmer made safe", async || {
        bench.board.told().last().map(String::as_str) == Some("D5 off")
    })
    .await;
    assert_eq!(bench.board.told(), ["D5 on", "D5 off"]);
    bench.app.shut_down().unwrap();
}
