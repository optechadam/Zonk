//! Notes, tones, tunes and Morse code.

use zonk_engine::{
    Command, Next, Program,
    fixtures::log,
    testing::{Bench, TONE_COMMANDS, block, catalog, number, project, when_started},
};

use crate::blocks::{broadcast, buzzer, note, wait, when_received};

#[test]
fn notes_have_a_short_silence_and_the_newest_sound_wins() {
    let mut bench = Bench::new(&[when_started(&[
        note("A4", 0.5),
        note("A4", 0.1),
        note("A4", 0.0),
    ])]);
    assert_eq!(bench.until(5_000), Next::Finished);
    assert_eq!(
        bench.devices.told,
        ["0 D5 440", "475 D5 quiet", "500 D5 440", "580 D5 quiet"]
    );

    let mut bench = Bench::new(&[
        when_started(&[note("A4", 0.5)]),
        when_started(&[wait(0.2), note("A5", 0.5)]),
    ]);
    bench.until(5_000);
    assert_eq!(
        bench.devices.told,
        ["0 D5 440", "200 D5 880", "675 D5 quiet"]
    );
}

#[test]
fn a_note_does_not_end_a_tone_that_replaced_it() {
    let start = block(
        "mod:buzzer:start_tone",
        "start",
        r#""SOCKET":"D5""#,
        &number("HZ", 9_999.0),
    );
    let mut bench = Bench::new(&[
        when_started(&[note("A4", 0.5)]),
        when_started(&[wait(0.1), start, wait(1.0), buzzer("stop", "")]),
    ]);
    assert_eq!(bench.until(5_000), Next::Finished);
    assert_eq!(
        bench.devices.told,
        ["0 D5 440", "100 D5 5000", "1100 D5 quiet"]
    );
}

#[test]
fn a_restarted_script_ends_its_own_note() {
    let mut bench = Bench::new(&[
        when_started(&[broadcast("go"), wait(0.1), broadcast("go")]),
        when_received("go", &[wait(0.05), note("A4", 1.0)]),
    ]);
    bench.until(120);
    assert_eq!(bench.devices.told, ["50 D5 440", "100 D5 quiet"]);
}

#[test]
fn tunes_follow_the_tempo_and_join_without_a_gap() {
    let tempo = |beats| block("zonk_set_tempo", "tempo", "", &number("TEMPO", beats));
    let play = buzzer("play_tune", r#","TUNE":"t""#);
    let text = project(&[when_started(&[
        play.clone(),
        tempo(240.0),
        play,
        log("end"),
    ])]);
    let tunes = r#"{"zonk_tunes":[{"id":"t","name":"verse","notes":"A4:1 R:1 A5:0.5"}],"#;
    let mut bench = Bench::from_text(&text.replacen('{', tunes, 1));
    assert_eq!(bench.until(5_000), Next::Finished);
    assert_eq!(
        bench.devices.told,
        [
            "0 D5 440",
            "475 D5 quiet",
            "1000 D5 880",
            "1225 D5 quiet",
            "1250 D5 440",
            "1475 D5 quiet",
            "1750 D5 880",
            "1850 D5 quiet"
        ]
    );
    assert_eq!(bench.reports[0].0, 1_875);
}

#[test]
fn morse_code_flashes_and_sounds_in_time() {
    let dot = block("zonk_set_morse_dot", "dot", "", &number("SECONDS", 0.1));
    let flash = block(
        "mod:led_button:flash_morse",
        "f",
        r#""SOCKET":"D16","CODE":".-""#,
        "",
    );
    let mut bench = Bench::new(&[when_started(&[dot, flash, log("end")])]);
    assert_eq!(bench.until(5_000), Next::Finished);
    assert_eq!(
        bench.devices.told,
        ["0 D16 on", "100 D16 off", "200 D16 on", "500 D16 off"]
    );
    assert_eq!(bench.reports[0].0, 1_200);

    let mut bench = Bench::new(&[when_started(&[buzzer("play_morse", r#","CODE":".""#)])]);
    bench.until(5_000);
    assert_eq!(bench.devices.told, ["0 D5 600", "150 D5 quiet"]);
}

#[test]
fn a_command_nothing_undoes_is_never_sent_for_a_while() {
    // A driver whose tone isn't undone by anything is a mistake that the drivers' check catches.
    let tones = vec![Command {
        undo: None,
        ..TONE_COMMANDS[0].clone()
    }];
    let mut catalog = catalog();
    for kind in ["mod:buzzer:play_note", "mod:buzzer:play_tune"] {
        if let Some(found) = catalog.get_mut(kind) {
            found.commands = tones.clone().into();
        }
    }
    let text = project(&[when_started(&[note("A4", 0.5)])]);
    let mut bench = Bench::from_program(Program::read(&text, &catalog).unwrap());
    assert_eq!(bench.until(1_000), Next::Finished);
    assert!(bench.devices.told.is_empty(), "{:?}", bench.devices.told);
    assert_eq!(bench.problems().len(), 1, "{:?}", bench.problems());
}
