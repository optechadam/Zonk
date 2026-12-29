//! The engine's tests run on pretend parts written by hand, because the engine can't use the real
//! drivers, which are built on top of it. These tests check that each pretend block still
//! declares what the real block of the same type does, so the engine's tests keep proving what a
//! project does on a real part.

use std::{borrow::Cow, collections::BTreeSet};

use zonk_board::Sockets;
use zonk_engine::{
    Catalog, Command, Field, ModuleBlock, Pattern, Range, Span, Type,
    testing::{self, ONLY_IN_TESTS},
};
use zonk_modules::Modules;

/// Every block of the modules that come with Zonk, read with the real drivers.
fn real_catalog() -> Catalog {
    let sockets = Sockets::base_hat();
    let modules = Modules::read(&[], &sockets);
    assert_eq!(modules.problems(), []);
    modules.catalog(&sockets)
}

/// What the engine uses of a reading: all of it but how it is shown live, which only the live
/// view uses.
fn used(field: &Field) -> (&str, Type, Option<Span>) {
    (&field.name, field.kind, field.range)
}

/// What the engine uses of each of a block's readings.
fn readings(block: &ModuleBlock) -> Vec<(&str, Type, Option<Span>)> {
    block.readings.iter().map(used).collect()
}

/// The command a block's pattern sends, by its name, if it sends one.
fn sent(pattern: &Pattern) -> Option<&str> {
    match pattern {
        Pattern::ForATime(found) => Some(&found.command),
        Pattern::Tune(found) => Some(&found.command),
        Pattern::Morse(found) => Some(&found.command),
        Pattern::Do(found) => Some(&found.command),
        Pattern::Remembered(found) => Some(&found.sent_by),
        Pattern::Give(_) | Pattern::When(_) => None,
    }
}

/// The command of a block's part with this name.
fn command<'a>(block: &'a ModuleBlock, name: &str) -> Option<&'a Command> {
    block.commands.iter().find(|command| command.name == name)
}

/// The commands a block can send: the one its pattern names, and the ones that undo it.
fn sends(block: &ModuleBlock) -> BTreeSet<&str> {
    let mut names = BTreeSet::new();
    let mut next = sent(&block.pattern);
    while let Some(name) = next.filter(|&name| names.insert(name)) {
        let undo = command(block, name).and_then(|found| found.undo.as_ref());
        next = undo.map(|undo| &*undo.command);
    }
    names
}

/// What differs between a pretend block and the real block of the same type.
fn differences(kind: &str, pretend: &ModuleBlock, real: &ModuleBlock) -> Vec<String> {
    let mut found = Vec::new();
    if pretend.pattern != real.pattern {
        let (pretend, real) = (&pretend.pattern, &real.pattern);
        found.push(format!("{kind}: pattern {pretend:?}, really {real:?}"));
    }
    if pretend.slots != real.slots {
        let (pretend, real) = (&pretend.slots, &real.slots);
        found.push(format!("{kind}: slots {pretend:?}, really {real:?}"));
    }
    let (pretend_reads, real_reads) = (readings(pretend), readings(real));
    if pretend_reads != real_reads {
        let (pretend, real) = (pretend_reads, real_reads);
        found.push(format!("{kind}: readings {pretend:?}, really {real:?}"));
    }
    for name in sends(pretend).union(&sends(real)) {
        let (pretend, real) = (command(pretend, name), command(real, name));
        if pretend != real {
            found.push(format!(
                "{kind}: command {name} {pretend:?}, really {real:?}"
            ));
        }
    }
    found
}

/// What is wrong with the pretend catalog: each block that differs from the real block of the
/// same type, each block that isn't real and isn't marked as only in tests, and each mark that
/// is wrong.
fn mismatches(pretend: &Catalog, only_in_tests: &[&str], real: &Catalog) -> Vec<String> {
    let mut found = Vec::new();
    for (kind, block) in pretend {
        let marked = only_in_tests.contains(&kind.as_str());
        match (real.get(kind), marked) {
            (Some(real), false) => found.extend(differences(kind, block, real)),
            (Some(_), true) => found.push(format!("{kind} is real but marked as only in tests")),
            (None, false) => found.push(format!(
                "{kind} isn't a real block and isn't marked as only in tests"
            )),
            (None, true) => {}
        }
    }
    let stale = only_in_tests
        .iter()
        .filter(|&&kind| !pretend.contains_key(kind));
    found.extend(stale.map(|kind| format!("{kind} is marked as only in tests but isn't one")));
    found
}

#[test]
fn every_pretend_block_that_is_real_declares_what_the_real_one_does() {
    assert_eq!(
        mismatches(&testing::catalog(), ONLY_IN_TESTS, &real_catalog()),
        Vec::<String>::new()
    );
}

#[test]
fn the_pretend_catalog_is_mostly_real_blocks() {
    let (pretend, real) = (testing::catalog(), real_catalog());
    let checked = pretend.keys().filter(|kind| real.contains_key(*kind));
    assert!(checked.count() > 2 * ONLY_IN_TESTS.len());
}

/// The real catalog with the buzzer's highest pitch changed.
fn with_highest_pitch(most: f64) -> Catalog {
    let mut real = real_catalog();
    for block in real.values_mut().filter(|block| block.module == "buzzer") {
        let mut commands = block.commands.to_vec();
        for command in commands.iter_mut().filter(|command| command.name == "tone") {
            let mut takes = command.takes.to_vec();
            for param in &mut takes {
                param.range = param.range.take().map(|range| Range { most, ..range });
            }
            command.takes = Cow::Owned(takes);
        }
        block.commands = Cow::Owned(commands);
    }
    real
}

#[test]
fn a_range_changed_in_a_real_driver_and_not_in_the_copy_is_found() {
    let found = mismatches(
        &testing::catalog(),
        ONLY_IN_TESTS,
        &with_highest_pitch(9000.0),
    );
    let tone_blocks = found
        .iter()
        .filter(|problem| problem.contains("command tone"));
    let blocks: Vec<&str> = tone_blocks
        .filter_map(|problem| problem.split(':').nth(2))
        .collect();
    assert_eq!(
        blocks,
        ["play_morse", "play_note", "play_tune", "start_tone"]
    );
    assert_eq!(found.len(), blocks.len(), "{found:?}");
}

#[test]
fn a_changed_reading_slot_pattern_or_undo_is_found() {
    let mut changed = real_catalog();
    let light = changed.get_mut("mod:led_button:set_light").unwrap();
    let mut commands = light.commands.to_vec();
    commands[0].undo = None;
    light.commands = Cow::Owned(commands);
    let distance = changed.get_mut("mod:distance:distance").unwrap();
    let mut readings = distance.readings.to_vec();
    readings[0].range = None;
    distance.readings = Cow::Owned(readings);
    let servo = changed.get_mut("mod:servo:turn").unwrap();
    servo.slots = Cow::Owned(servo.slots[..1].to_vec());
    let distance = changed["mod:distance:distance"].pattern.clone();
    let level = changed.get_mut("mod:light_sensor:level").unwrap();
    level.pattern = distance;
    let found = mismatches(&testing::catalog(), ONLY_IN_TESTS, &changed);
    let starts: Vec<String> = found
        .iter()
        .map(|problem| problem.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(
        starts,
        [
            "mod:distance:distance: readings",
            "mod:led_button:set_light: command",
            "mod:light_sensor:level: pattern",
            "mod:servo:turn: slots",
        ]
    );
}

#[test]
fn a_pretend_block_that_isnt_real_must_be_marked() {
    let (pretend, real) = (testing::catalog(), real_catalog());
    let (first, rest) = ONLY_IN_TESTS.split_first().unwrap();
    assert_eq!(
        mismatches(&pretend, rest, &real),
        [format!(
            "{first} isn't a real block and isn't marked as only in tests"
        )]
    );
}

#[test]
fn a_mark_on_a_real_block_or_on_no_block_is_wrong() {
    let (pretend, real) = (testing::catalog(), real_catalog());
    let mut marks = ONLY_IN_TESTS.to_vec();
    marks.extend(["mod:servo:turn", "mod:servo:dance"]);
    assert_eq!(
        mismatches(&pretend, &marks, &real),
        [
            "mod:servo:turn is real but marked as only in tests",
            "mod:servo:dance is marked as only in tests but isn't one",
        ]
    );
}
