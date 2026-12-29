//! Buttons, distance, light level, temperature, the screen, the servo and strips of LEDs.

use zonk_board::HardwareError;
use zonk_engine::{
    BlockError, DeviceId, Next, Program, Reading, Report,
    fixtures::{change, log, log_value, repeat, variable},
    testing::{Bench, block, block_error, catalog, number, project, when_started, with_next},
};
use zonk_errors::ZonkError;

use crate::blocks::{
    air, clear_screen, distance, leds_off, light_level, no_echo, screen_color, set_all_leds,
    set_led, show, turn_servo, wait, when_closer, when_light, when_pressed,
};

#[test]
fn a_press_starts_a_script_once() {
    let mut bench = Bench::new(&[when_pressed(&[log("pressed")])]);
    bench.set("D16", Ok(Reading::truth(false)));
    bench.until(50);
    bench.set("D16", Ok(Reading::truth(true)));
    bench.until(500);
    assert_eq!(bench.lines(), ["pressed"]);
    bench.set("D16", Ok(Reading::truth(false)));
    bench.until(600);
    bench.set("D16", Ok(Reading::truth(true)));
    assert!(
        matches!(bench.until(700), Next::At(_)),
        "it waits for more presses"
    );
    assert_eq!(bench.lines(), ["pressed", "pressed"]);
}

#[test]
fn a_button_held_at_the_start_must_be_let_go_first() {
    let mut bench = Bench::new(&[when_pressed(&[log("pressed")])]);
    bench.set("D16", Ok(Reading::truth(true)));
    bench.until(100);
    assert_eq!(bench.lines(), Vec::<&str>::new());
    bench.set("D16", Ok(Reading::truth(false)));
    bench.until(200);
    bench.set("D16", Ok(Reading::truth(true)));
    bench.until(300);
    assert_eq!(bench.lines(), ["pressed"]);
}

#[test]
fn a_press_while_its_script_runs_is_ignored() {
    let mut bench = Bench::new(&[when_pressed(&[log("top"), wait(0.5), log("end")])]);
    for (now, on) in [
        (50, false),
        (100, true),
        (200, false),
        (300, true),
        (2_000, false),
    ] {
        bench.set("D16", Ok(Reading::truth(on)));
        bench.until(now);
    }
    assert_eq!(bench.lines(), ["top", "end"]);
}

#[test]
fn coming_closer_happens_once_until_it_moves_away_again() {
    let mut bench = Bench::new(&[when_closer(
        20.0,
        &[change("n", 1.0), log_value(&variable("n"))],
    )]);
    let mut now = 0;
    for (cm, count) in [
        (30.0, 0),
        (20.0, 0),
        (19.9, 1),
        (21.9, 1),
        (19.0, 1),
        (22.0, 1),
        (19.0, 2),
    ] {
        bench.set("D22", Ok(Reading::number(cm)));
        now += 100;
        bench.until(now);
        assert_eq!(bench.lines().len(), count, "at {cm} cm");
    }
}

#[test]
fn a_level_reads_as_a_whole_number_once_the_sensor_is_ready() {
    let mut bench = Bench::new(&[when_started(&[log_value(&light_level())])]);
    bench.until(100);
    assert!(bench.lines().is_empty(), "it waits for the first reading");
    bench.set("A0", Ok(Reading::number(41.6)));
    assert_eq!(bench.until(200), Next::Finished);
    assert_eq!(bench.lines(), ["42"]);
}

#[test]
fn temperature_has_one_decimal_in_either_scale_and_humidity_is_whole() {
    let mut bench = Bench::new(&[when_started(&[
        log_value(&air("temperature", r#","SCALE":"C""#)),
        log_value(&air("temperature", r#","SCALE":"F""#)),
        log_value(&air("humidity", "")),
    ])]);
    bench.until(100);
    assert!(bench.lines().is_empty(), "it waits for the first reading");
    let reading = Reading::number_list(&[21.44, 45.6]);
    bench.set("D5", Ok(reading));
    assert_eq!(bench.until(200), Next::Finished);
    assert_eq!(bench.lines(), ["21.4", "70.6", "46"]);
}

#[test]
fn a_lost_temperature_sensor_stops_its_script_and_brings_it_back() {
    let mut bench = Bench::new(&[when_started(&[log_value(&air("humidity", ""))])]);
    let lost = ZonkError::from(HardwareError::ClimateNoAnswer {
        socket: "D5".into(),
        misses: 5,
    });
    bench.set("D5", Err(lost));
    bench.until(300);
    assert_eq!(bench.problems(), ["0 humidity climate_no_answer"]);
    let reading = Reading::number_list(&[-3.0, 80.0]);
    bench.set("D5", Ok(reading));
    assert_eq!(bench.until(600), Next::Finished);
    assert_eq!(bench.lines(), ["80"]);
    assert!(
        bench
            .reports
            .iter()
            .any(|(_, report)| *report == Report::SensorBack(DeviceId::new(0)))
    );
}

#[test]
fn a_screen_shows_any_type_and_keeps_the_project_running_until_stopped() {
    let text = block("zonk_text", "t", r#""TEXT":"Hi""#, "");
    let truth = block("zonk_boolean", "y", r#""BOOL":"true""#, "");
    let mut bench = Bench::new(&[when_started(&[
        show(1, &text),
        show(2, &block("zonk_number", "n", r#""NUM":2.5"#, "")),
        show(2, &truth),
    ])]);
    assert!(matches!(bench.until(100), Next::KeepingOn));
    assert_eq!(
        bench.devices.told,
        ["0 I2C line 1 Hi", "0 I2C line 2 2.5", "0 I2C line 2 true"]
    );
}

#[test]
fn clearing_the_screen_lets_the_project_end() {
    let text = block("zonk_text", "t", r#""TEXT":"Bye""#, "");
    let mut bench = Bench::new(&[when_started(&[show(1, &text), clear_screen()])]);
    assert_eq!(bench.until(100), Next::Finished);
    assert_eq!(bench.devices.told, ["0 I2C line 1 Bye", "0 I2C clear"]);
}

#[test]
fn screen_colors_are_whole_numbers_from_0_to_255() {
    let mut bench = Bench::new(&[when_started(&[
        screen_color(0.0, 127.6, 255.0),
        screen_color(-20.0, 300.0, 12.4),
    ])]);
    assert!(matches!(bench.until(100), Next::KeepingOn));
    assert_eq!(
        bench.devices.told,
        ["0 I2C color 0 128 255", "0 I2C color 0 255 12"]
    );
    assert!(
        bench.printed().is_empty(),
        "a color past either end goes to it quietly"
    );
}

#[test]
fn an_led_is_set_by_its_number_which_any_number_block_can_give() {
    let mut bench = Bench::new(&[when_started(&[repeat(
        3.0,
        &[change("n", 1.0), set_led(&variable("n"), 255.0, 0.0, 0.0)],
    )])]);
    assert!(matches!(bench.until(100), Next::KeepingOn), "they stay lit");
    assert_eq!(
        bench.devices.told,
        [
            "0 PWM led 1 255 0 0",
            "0 PWM led 2 255 0 0",
            "0 PWM led 3 255 0 0"
        ]
    );
    bench.stop();
    assert_eq!(
        bench.devices.told[3..],
        ["0 all safe"],
        "stopping makes every part safe, which turns a strip off"
    );
}

#[test]
fn a_strip_s_colors_are_whole_numbers_from_0_to_255_and_off_lets_the_project_end() {
    let number = |led: f64| block("zonk_number", "n", &format!(r#""NUM":{led}"#), "");
    let mut bench = Bench::new(&[when_started(&[
        set_all_leds(-20.0, 127.6, 300.0),
        set_led(&number(2.5), 1.0, 2.0, 3.0),
        leds_off(),
    ])]);
    assert_eq!(bench.until(100), Next::Finished);
    assert_eq!(
        bench.devices.told,
        [
            "0 PWM all 0 128 255",
            "0 PWM led 2.5 1 2 3",
            "0 PWM ring off"
        ],
        "the LED's number goes to the strip as it is, so the strip can say it has none"
    );
}

#[test]
fn a_block_sends_the_inputs_its_driver_declares_even_ones_no_built_in_driver_has() {
    let spin = |turns: f64, way: &str| {
        let fields = format!(r#""SOCKET":"PWM","WAY":"{way}""#);
        block(
            "mod:led_strip:spin",
            "spin",
            &fields,
            &number("TURNS", turns),
        )
    };
    let mut bench = Bench::new(&[when_started(&[spin(2.6, "back"), spin(12.0, "clockwise")])]);
    bench.until(100);
    assert_eq!(
        bench.devices.told,
        [
            "0 PWM spin [Number(3.0), Boolean(false)]",
            "0 PWM spin [Number(10.0), Boolean(true)]"
        ],
        "the number is rounded and kept in its range, and the choice sends its value"
    );
    let wrong = project(&[when_started(&[spin(1.0, "sideways")])]);
    let problem = Program::read(&wrong, &catalog()).unwrap_err();
    assert_eq!(
        block_error(&problem.error),
        BlockError::UnknownChoice {
            choice: "sideways".into()
        }
    );
}

#[test]
fn a_servo_turns_from_0_to_180_degrees_and_keeps_the_project_running() {
    let angle = |degrees: f64| block("zonk_number", "n", &format!(r#""NUM":{degrees}"#), "");
    let mut bench = Bench::new(&[when_started(&[
        turn_servo(&angle(90.0)),
        turn_servo(&angle(-30.0)),
        turn_servo(&angle(400.0)),
        turn_servo(&angle(12.5)),
    ])]);
    assert!(matches!(bench.until(100), Next::KeepingOn));
    assert_eq!(
        bench.devices.told,
        [
            "0 PWM 90.0 degrees",
            "0 PWM 0.0 degrees",
            "0 PWM 180.0 degrees",
            "0 PWM 12.5 degrees"
        ]
    );
}

#[test]
fn a_servos_angle_is_the_one_it_was_last_told_and_unknown_before_that() {
    let angle = block("mod:servo:angle", "where", r#""SOCKET":"PWM""#, "");
    let number = |degrees: f64| block("zonk_number", "n", &format!(r#""NUM":{degrees}"#), "");
    let mut bench = Bench::new(&[when_started(&[
        turn_servo(&number(30.0)),
        log_value(&angle),
        turn_servo(&number(500.0)),
        log_value(&angle),
        turn_servo(&number(12.34)),
        log_value(&angle),
    ])]);
    assert!(matches!(bench.until(100), Next::KeepingOn));
    assert_eq!(bench.lines(), ["30", "180", "12.3"]);

    let mut early = Bench::new(&[when_started(&[log_value(&angle), log("never")])]);
    assert_eq!(early.until(100), Next::Finished);
    assert_eq!(early.problems(), ["0 where not_sent_yet"]);
    assert_eq!(early.lines(), Vec::<&str>::new());
}

#[test]
fn a_servo_angle_past_an_end_says_where_it_went_once_for_each_block() {
    let number = |degrees: f64| block("zonk_number", "n", &format!(r#""NUM":{degrees}"#), "");
    let mut bench = Bench::new(&[when_started(&[
        turn_servo(&number(90.0)),
        turn_servo(&number(180.0)),
        turn_servo(&number(0.0)),
        repeat(3.0, &[turn_servo(&number(270.0))]),
        turn_servo(&number(-45.5)),
        turn_servo(&number(-45.5)),
    ])]);
    assert!(matches!(bench.until(100), Next::KeepingOn));
    assert_eq!(
        bench.printed(),
        [
            "The servo turns from 0 to 180 degrees, so it went to 180 instead of 270.",
            "The servo turns from 0 to 180 degrees, so it went to 0 instead of -45.5.",
            "The servo turns from 0 to 180 degrees, so it went to 0 instead of -45.5.",
        ]
    );
    assert!(bench.problems().is_empty());
}

#[test]
fn going_above_happens_once_until_the_level_drops_back() {
    let mut bench = Bench::new(&[when_light(true, 50.0, &[log("bright")])]);
    let mut now = 0;
    for (level, count) in [
        (40.0, 0),
        (50.0, 0),
        (50.5, 1),
        (48.5, 1),
        (60.0, 1),
        (48.0, 1),
        (51.0, 2),
    ] {
        bench.set("A0", Ok(Reading::number(level)));
        now += 100;
        bench.until(now);
        assert_eq!(bench.lines().len(), count, "at {level}");
    }
}

#[test]
fn an_event_can_watch_any_number_reading_a_driver_declares() {
    // No built-in driver has a "when" block on its second reading, a humidity.
    let humid = block(
        "mod:temp_humidity:when_humid",
        "humid",
        r#""SOCKET":"D5","LIMIT":60"#,
        "",
    );
    let fields = r#""SOCKET":"D5","LIMIT":77,"SCALE":"F""#;
    let warmer = block("mod:temp_humidity:when_warmer", "warmer", fields, "");
    let mut bench = Bench::new(&[
        with_next(&humid, &[log("humid")]),
        with_next(&warmer, &[log("warm")]),
    ]);
    let mut now = 0;
    for (celsius, humidity, seen) in [
        (20.0, 50.0, &[][..]),
        (20.0, 61.0, &["humid"][..]),
        (24.5, 59.0, &["humid"][..]),
        (25.5, 61.0, &["humid", "warm"][..]),
        (24.5, 58.0, &["humid", "warm"][..]),
        (24.5, 61.0, &["humid", "warm", "humid"][..]),
        (26.0, 61.0, &["humid", "warm", "humid"][..]),
        (23.5, 61.0, &["humid", "warm", "humid"][..]),
        (26.0, 61.0, &["humid", "warm", "humid", "warm"][..]),
    ] {
        bench.set("D5", Ok(Reading::number_list(&[celsius, humidity])));
        now += 100;
        bench.until(now);
        assert_eq!(bench.lines(), seen, "at {celsius} °C and {humidity}%");
    }
}

#[test]
fn going_below_happens_once_until_the_level_rises_back() {
    let mut bench = Bench::new(&[when_light(false, 30.0, &[log("dark")])]);
    let mut now = 0;
    for (level, count) in [
        (40.0, 0),
        (35.0, 0),
        (29.5, 1),
        (31.5, 1),
        (10.0, 1),
        (32.0, 1),
        (29.0, 2),
    ] {
        bench.set("A0", Ok(Reading::number(level)));
        now += 100;
        bench.until(now);
        assert_eq!(bench.lines().len(), count, "at {level}");
    }
}

#[test]
fn a_level_event_at_the_ends_can_still_happen_again() {
    let mut bench = Bench::new(&[
        when_light(true, 0.0, &[log("above")]),
        when_light(false, 100.0, &[log("below")]),
    ]);
    for (now, level) in [(100, 0.0), (200, 100.0), (300, 0.0), (400, 100.0)] {
        bench.set("A0", Ok(Reading::number(level)));
        bench.until(now);
    }
    assert_eq!(bench.lines(), ["below", "above", "below", "above"]);
}

#[test]
fn a_level_already_past_its_number_at_the_start_happens_straight_away_and_once() {
    let mut bench = Bench::new(&[when_light(false, 30.0, &[log("dark")])]);
    for (now, level) in [(100, 10.0), (200, 12.0), (300, 33.0), (400, 10.0)] {
        bench.set("A0", Ok(Reading::number(level)));
        bench.until(now);
    }
    assert_eq!(
        bench.lines(),
        ["dark", "dark"],
        "dark at the start, then again only after going at least 2 back past 30"
    );

    let mut bench = Bench::new(&[when_light(true, 30.0, &[log("bright")])]);
    for (now, level) in [(100, 80.0), (200, 90.0)] {
        bench.set("A0", Ok(Reading::number(level)));
        bench.until(now);
    }
    assert_eq!(bench.lines(), ["bright"]);
}

#[test]
fn a_level_sensor_lost_and_back_while_still_past_its_number_happens_again() {
    let mut bench = Bench::new(&[when_light(false, 30.0, &[log("dark")])]);
    let lost = ZonkError::from(HardwareError::BusUnavailable {
        detail: "the analog chip doesn't answer".into(),
    });
    for (now, reading) in [
        (100, Ok(Reading::number(10.0))),
        (200, Err(lost)),
        (300, Ok(Reading::number(10.0))),
        (400, Ok(Reading::number(10.0))),
    ] {
        bench.set("A0", reading);
        bench.until(now);
    }
    assert_eq!(bench.lines(), ["dark", "dark"]);
}

#[test]
fn a_reading_of_the_wrong_kind_stops_the_script_rather_than_being_converted() {
    let mut bench = Bench::new(&[when_started(&[log_value(&light_level()), log("after")])]);
    bench.set("A0", Ok(Reading::truth(true)));
    bench.until(200);
    assert!(bench.lines().is_empty(), "{:?}", bench.lines());
    let problems = bench.problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].ends_with(" internal"), "{problems:?}");
}

#[test]
fn an_event_given_the_wrong_kind_of_reading_says_so_once_and_waits_for_a_good_one() {
    let mut bench = Bench::new(&[when_light(true, 50.0, &[log("bright")])]);
    for now in [100, 200, 300] {
        bench.set("A0", Ok(Reading::truth(true)));
        bench.until(now);
    }
    let problems = bench.problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].ends_with(" internal"), "{problems:?}");
    assert!(bench.lines().is_empty());
    for (now, level) in [(400, 10.0), (500, 90.0)] {
        bench.set("A0", Ok(Reading::number(level)));
        bench.until(now);
    }
    assert_eq!(bench.lines(), ["bright"]);
}

#[test]
fn a_lost_level_sensor_is_reported_and_its_event_works_again() {
    let mut bench = Bench::new(&[when_light(true, 50.0, &[log("bright")])]);
    let lost = ZonkError::from(HardwareError::BusUnavailable {
        detail: "the analog chip doesn't answer".into(),
    });
    bench.set("A0", Err(lost));
    bench.until(300);
    assert_eq!(bench.problems().len(), 1, "{:?}", bench.problems());
    for (now, level) in [(400, 10.0), (500, 90.0)] {
        bench.set("A0", Ok(Reading::number(level)));
        bench.until(now);
    }
    assert_eq!(bench.lines(), ["bright"]);
    assert!(
        bench
            .reports
            .iter()
            .any(|(_, report)| *report == Report::SensorBack(DeviceId::new(0)))
    );
}

#[test]
fn something_already_close_at_the_start_happens_once_until_it_moves_away() {
    let mut bench = Bench::new(&[when_closer(20.0, &[log("close")])]);
    for (now, cm, count) in [
        (100, 10.0, 1),
        (200, 15.0, 1),
        (300, 25.0, 1),
        (400, 10.0, 2),
    ] {
        bench.set("D22", Ok(Reading::number(cm)));
        bench.until(now);
        assert_eq!(bench.lines().len(), count);
    }
}

#[test]
fn the_furthest_limit_can_happen_again() {
    let mut bench = Bench::new(&[when_closer(350.0, &[log("close")])]);
    for (now, cm) in [(100, 350.0), (200, 340.0), (300, 350.0), (400, 340.0)] {
        bench.set("D22", Ok(Reading::number(cm)));
        bench.until(now);
    }
    assert_eq!(bench.lines(), ["close", "close"]);
}

#[test]
fn distance_reads_in_either_unit_and_waits_for_the_first_reading() {
    let mut bench = Bench::new(&[when_started(&[
        log_value(&distance("cm")),
        log_value(&distance("in")),
    ])]);
    bench.until(100);
    assert!(bench.lines().is_empty());
    bench.set("D22", Ok(Reading::number(204.127_224)));
    assert_eq!(bench.until(200), Next::Finished);
    assert_eq!(bench.lines(), ["204.1", "80.4"]);
}

#[test]
fn a_lost_sensor_stops_its_script_and_brings_it_back() {
    let mut bench = Bench::new(&[
        when_started(&[log("top"), log_value(&distance("cm")), log("end")]),
        when_started(&[wait(0.2), log("other")]),
    ]);
    bench.set("D22", Err(no_echo()));
    assert!(matches!(bench.until(500), Next::At(_)));
    assert_eq!(bench.problems(), ["0 distance sensor_no_echo"]);
    assert_eq!(bench.lines(), ["top", "other"]);
    bench.set("D22", Ok(Reading::number(5.0)));
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.lines(), ["top", "other", "top", "5", "end"]);
    assert!(
        bench
            .reports
            .contains(&(510, Report::SensorBack(DeviceId::new(0))))
    );
}

#[test]
fn a_lost_sensor_event_is_reported_once_and_works_again() {
    let mut bench = Bench::new(&[when_closer(20.0, &[log("close")])]);
    for (now, reading) in [
        (100, Ok(Reading::number(30.0))),
        (200, Err(no_echo())),
        (300, Ok(Reading::NotReady)),
        (400, Ok(Reading::number(10.0))),
        (500, Ok(Reading::number(30.0))),
        (600, Ok(Reading::number(10.0))),
    ] {
        bench.set("D22", reading);
        bench.until(now);
    }
    assert_eq!(bench.problems(), ["110 closer sensor_no_echo"]);
    assert_eq!(
        bench.lines(),
        ["close", "close"],
        "close when it came back counts as its first reading"
    );
    let back = bench
        .reports
        .iter()
        .filter(|(_, report)| *report == Report::SensorBack(DeviceId::new(0)));
    assert_eq!(back.count(), 1);
}
