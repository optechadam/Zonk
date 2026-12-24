//! One driver for each kind of part: the `type` of a signal in a module file. A driver reads its
//! settings, says what blocks can do with the part, and connects it to the board.

use std::fmt;

use serde::de::DeserializeOwned;
use zonk_board::{Board, HardwareError, Place, SocketKind, Wire};
use zonk_engine::{Act, Action, Field, Reading, Slot};
use zonk_errors::ZonkError;

use crate::error::Fault;

mod analog;
mod dht;
mod digital_in;
mod digital_out;
mod led_strip;
mod pulse_echo;
mod servo;
mod text_screen;
mod tone;

/// Every kind of part Zonk can use.
pub(crate) const DRIVERS: [&Driver; 9] = [
    &digital_out::DRIVER,
    &digital_in::DRIVER,
    &tone::DRIVER,
    &pulse_echo::DRIVER,
    &analog::DRIVER,
    &dht::DRIVER,
    &text_screen::DRIVER,
    &servo::DRIVER,
    &led_strip::DRIVER,
];

/// Reads a signal's settings, as its module file gives them without `type`, with the signal's
/// name for faults.
pub type ReadSettings = fn(&str, toml::Table) -> Result<Box<dyn Signal>, Fault>;

/// One kind of part.
#[derive(Debug)]
pub struct Driver {
    /// The `type` of its signals in a module file, such as `analog`.
    pub kind: &'static str,
    /// The kind of socket it goes in.
    pub socket: SocketKind,
    /// What its parts read, in the order [`Part::read`] gives them. A part that reads nothing has
    /// none.
    pub readings: &'static [Field],
    /// What a block can `use` it for: the name after the dot, what it does, and the slots its
    /// words must have.
    pub actions: &'static [(&'static str, Action, &'static [Slot])],
    /// Reads a signal's settings, as its module file gives them without `type`, with the
    /// signal's name for faults.
    pub read: ReadSettings,
}

impl Driver {
    /// What a block can do with this part, and the slots its words must have.
    pub(crate) fn action(
        &self,
        signal: &dyn Signal,
        name: &str,
    ) -> Option<(Action, &'static [Slot])> {
        let found = self.actions.iter().find(|(action, _, _)| *action == name);
        found
            .filter(|_| signal.can(name))
            .map(|&(_, action, slots)| (action, slots))
    }
}

/// One signal of a module, read from its file and ready to connect.
pub trait Signal: fmt::Debug + Send + Sync {
    /// The wire of the socket it uses. A part on the bus is found by its address, so it says
    /// the first.
    fn wire(&self) -> Wire;

    /// Whether its settings let it do this action, which its driver offers.
    fn can(&self, _action: &str) -> bool {
        true
    }

    /// Connects it to the board, at this place, called `socket` in messages.
    ///
    /// # Errors
    ///
    /// What the board says, such as `SocketBusy`.
    fn connect(
        &self,
        board: &dyn Board,
        place: &Place,
        socket: String,
    ) -> Result<Box<dyn Part>, HardwareError>;
}

/// A connected part, which a running project tells what to do and reads.
pub trait Part: Send {
    /// Its socket, for messages.
    fn socket(&self) -> &str;

    /// Does what a block asks.
    ///
    /// # Errors
    ///
    /// What the board says, or that this part can't do it.
    fn act(&mut self, act: Act) -> Result<(), ZonkError>;

    /// Its latest reading.
    ///
    /// # Errors
    ///
    /// What the board says, or that this part reads nothing.
    fn read(&mut self) -> Result<Reading, ZonkError> {
        Err(wrong_part(self.socket()))
    }

    /// Whether it reads the world, so a run can wait for it to come back when it is lost.
    fn is_sensor(&self) -> bool {
        false
    }

    /// Turns it off, makes it quiet or lets it go limp, as a run ends.
    ///
    /// # Errors
    ///
    /// What the board says.
    fn make_safe(&mut self) -> Result<(), HardwareError> {
        Ok(())
    }
}

/// The driver for signals of this `type`.
pub(crate) fn driver(kind: &str) -> Option<&'static Driver> {
    DRIVERS.into_iter().find(|driver| driver.kind == kind)
}

/// Reads a signal from its module file: its `type` picks the driver, which reads the rest.
pub(crate) fn read_signal(
    name: &str,
    mut settings: toml::Table,
) -> Result<(&'static Driver, Box<dyn Signal>), Fault> {
    let kind = match settings.remove("type") {
        Some(toml::Value::String(kind)) => kind,
        Some(other) => {
            let found = other.type_str();
            return Err(not_toml(
                name,
                &format!("invalid type: {found}, expected a string for `type`"),
            ));
        }
        None => return Err(not_toml(name, "missing field `type`")),
    };
    let Some(driver) = driver(&kind) else {
        let known = DRIVERS
            .map(|driver| format!("`{}`", driver.kind))
            .join(", ");
        return Err(not_toml(
            name,
            &format!("unknown variant `{kind}`, expected one of {known}"),
        ));
    };
    Ok((driver, (driver.read)(name, settings)?))
}

/// Reads a driver's own settings with serde, which says what is missing or unknown, and which
/// setting is wrong.
pub(crate) fn settings<T: DeserializeOwned>(name: &str, settings: toml::Table) -> Result<T, Fault> {
    serde_path_to_error::deserialize(toml::Value::Table(settings)).map_err(|error| {
        let path = error.path().to_string();
        let said = error.into_inner();
        if path == "." {
            not_toml(name, said.message())
        } else {
            not_toml(name, &format!("{path}: {}", said.message()))
        }
    })
}

/// The wire a pin names. `BadPin` for a pin that isn't 1 or 2.
pub(crate) fn wire(name: &str, pin: u8) -> Result<Wire, Fault> {
    match pin {
        1 => Ok(Wire::First),
        2 => Ok(Wire::Second),
        _ => Err(Fault::BadPin {
            signal: name.to_owned(),
            pin,
        }),
    }
}

fn not_toml(name: &str, said: &str) -> Fault {
    Fault::NotToml(format!("signal {name}: {said}"))
}

/// What a part says when a block asks it for something it can't do, or there is no such part.
pub(crate) fn wrong_part(socket: &str) -> ZonkError {
    HardwareError::PinFailed {
        socket: socket.to_owned(),
        detail: "no such part, or it can't do that".into(),
    }
    .into()
}

/// What is wrong with the list of drivers, if anything: two with the same `type`, a driver that
/// offers one action twice, or an action that doesn't fit the driver's readings, slots or other
/// actions.
#[cfg(test)]
pub(crate) fn check(drivers: &[&Driver]) -> Result<(), String> {
    use std::collections::BTreeSet;

    let mut kinds = BTreeSet::new();
    for driver in drivers {
        if !kinds.insert(driver.kind) {
            return Err(format!("two drivers are for {}", driver.kind));
        }
        let mut actions = BTreeSet::new();
        for &(name, action, slots) in driver.actions {
            if !actions.insert(name) {
                return Err(format!("{} offers {name} twice", driver.kind));
            }
            check_action(driver, action, slots)
                .map_err(|why| format!("{} {name}: {why}", driver.kind))?;
        }
    }
    Ok(())
}

/// What is wrong with one of a driver's actions, if anything.
#[cfg(test)]
fn check_action(driver: &Driver, action: Action, slots: &[Slot]) -> Result<(), String> {
    use zonk_engine::{ChangedBy, Type, Watch, When};

    let reading = |field: usize| driver.readings.get(field).map(|field| field.kind);
    let needs = |slot: Slot, why: &str| {
        if slots.contains(&slot) {
            Ok(())
        } else {
            Err(format!("{why} a {} slot it hasn't", slot.name()))
        }
    };
    let changed_by = |changed_by: Option<ChangedBy>| match changed_by {
        None => Ok(()),
        Some(ChangedBy::Unit) => needs(Slot::Unit, "it is changed by"),
        Some(ChangedBy::Scale) => needs(Slot::Scale, "it is changed by"),
    };
    let passes = matches!(
        action,
        Action::When(When {
            watch: Watch::Passes { .. },
            ..
        })
    );
    for slot in [Slot::Limit, Slot::Compare] {
        if slots.contains(&slot) && !passes {
            let slot = slot.name();
            return Err(format!(
                "only a block that waits to pass a limit has a {slot} slot"
            ));
        }
    }
    match action {
        Action::Give(give) => {
            if reading(give.field) != Some(give.gives) {
                return Err(format!("reading {} isn't a {}", give.field, give.gives));
            }
            changed_by(give.changed_by)?;
        }
        Action::Remembered(remembered) => {
            let sent_by = driver
                .actions
                .iter()
                .find(|(name, _, _)| *name == remembered.sent_by);
            if sent_by.is_none() {
                return Err(format!("there is no {} action", remembered.sent_by));
            }
        }
        Action::When(when) => match when.watch {
            Watch::TurnsTrue if reading(when.field) != Some(Type::Boolean) => {
                return Err(format!("reading {} isn't a boolean", when.field));
            }
            Watch::TurnsTrue => {}
            Watch::Passes {
                compare,
                changed_by: by,
                start,
            } => {
                let field = driver.readings.get(when.field);
                let range = field.filter(|field| field.kind == Type::Number);
                let Some(range) = range.and_then(|field| field.range) else {
                    return Err(format!(
                        "reading {} isn't a number with a range",
                        when.field
                    ));
                };
                if !(range.least..=range.most).contains(&start) {
                    return Err(format!("its limit starts outside {range:?}"));
                }
                needs(Slot::Limit, "it waits to pass")?;
                if compare.is_none() {
                    needs(Slot::Compare, "it chooses above or below with")?;
                }
                changed_by(by)?;
            }
        },
        _ => {}
    }
    Ok(())
}

/// What the drivers' blocks say when they ask for a value that hasn't been sent yet, for the test
/// that checks every area's errors together.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<zonk_engine::BlockError> {
    let actions = DRIVERS.iter().flat_map(|driver| driver.actions);
    actions
        .filter_map(|(_, action, _)| match action {
            Action::Remembered(remembered) => Some(zonk_engine::BlockError::NotSentYet {
                not_yet: remembered.not_yet,
            }),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod testing {
    //! Connecting one part straight from its settings, for the drivers' tests.

    use zonk_board::{MemoryBoard, SocketId};

    use super::{Part, read_signal};

    /// Connects a part, written as a module file writes its signal, to a socket of the board.
    pub(crate) fn connect(board: &MemoryBoard, socket: &str, signal: &str) -> Box<dyn Part> {
        let settings: toml::Table = toml::from_str(signal).unwrap();
        let (_, signal) = read_signal("test", settings).unwrap();
        let id: SocketId = socket.parse().unwrap();
        let place = zonk_board::Place::new(id, signal.wire());
        signal.connect(board, &place, socket.into()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_driver_has_its_own_type_and_offers_each_action_once() {
        assert_eq!(check(&DRIVERS), Ok(()));
        let twice = [&digital_out::DRIVER, &digital_out::DRIVER];
        assert_eq!(check(&twice), Err("two drivers are for digital_out".into()));
        let doubled = Driver {
            actions: &[
                ("set", Action::Set, &[Slot::Socket, Slot::OnOff]),
                ("set", Action::Set, &[Slot::Socket, Slot::OnOff]),
            ],
            ..digital_out::DRIVER
        };
        assert_eq!(
            check(&[&doubled]),
            Err("digital_out offers set twice".into())
        );
    }

    /// Checks a pretend distance sensor that offers only this action, with these slots.
    fn with_only(action: Action, slots: &'static [Slot]) -> Result<(), String> {
        let actions: &'static [(&'static str, Action, &'static [Slot])] =
            Box::leak(Box::new([("try", action, slots)]));
        check(&[&Driver {
            actions,
            ..pulse_echo::DRIVER
        }])
    }

    #[test]
    fn a_value_block_must_give_a_reading_the_driver_has_changed_by_a_slot_it_has() {
        use zonk_engine::{ChangedBy, Give, Places, Type};

        let give = Give {
            field: 0,
            gives: Type::Number,
            changed_by: None,
            places: Places::Exact,
        };
        assert_eq!(with_only(Action::Give(give), &[Slot::Socket]), Ok(()));
        let second = Give { field: 1, ..give };
        assert_eq!(
            with_only(Action::Give(second), &[Slot::Socket]),
            Err("pulse_echo try: reading 1 isn't a number".into())
        );
        let truth = Give {
            gives: Type::Boolean,
            ..give
        };
        assert_eq!(
            with_only(Action::Give(truth), &[Slot::Socket]),
            Err("pulse_echo try: reading 0 isn't a boolean".into())
        );
        for (changed_by, slot) in [
            (ChangedBy::Unit, Slot::Unit),
            (ChangedBy::Scale, Slot::Scale),
        ] {
            let changed = Give {
                changed_by: Some(changed_by),
                ..give
            };
            assert_eq!(
                with_only(Action::Give(changed), &[Slot::Socket]),
                Err(format!(
                    "pulse_echo try: it is changed by a {} slot it hasn't",
                    slot.name()
                ))
            );
            let slots: &'static [Slot] = Box::leak(Box::new([Slot::Socket, slot]));
            assert_eq!(with_only(Action::Give(changed), slots), Ok(()));
        }
    }

    #[test]
    fn a_remembered_value_must_be_sent_by_an_action_the_driver_has() {
        use zonk_engine::{NotYet, Remembered, Type};

        let remembered = Remembered {
            sent_by: "spin",
            gives: Type::Number,
            not_yet: NotYet {
                code: "spin_unknown",
                says: "Spin it first.",
            },
        };
        assert_eq!(
            with_only(Action::Remembered(remembered), &[Slot::Socket]),
            Err("pulse_echo try: there is no spin action".into())
        );
        let own = Remembered {
            sent_by: "try",
            ..remembered
        };
        assert_eq!(with_only(Action::Remembered(own), &[Slot::Socket]), Ok(()));
    }

    #[test]
    fn an_event_watches_a_reading_of_its_type_with_the_slots_it_needs() {
        use zonk_engine::{ChangedBy, Compare, Field, Watch, When};

        let pressed = When {
            field: 0,
            watch: Watch::TurnsTrue,
        };
        assert_eq!(
            with_only(Action::When(pressed), &[Slot::Socket]),
            Err("pulse_echo try: reading 0 isn't a boolean".into())
        );
        let switch = |action| Driver {
            actions: Box::leak(Box::new([("when", action, &[Slot::Socket][..])])),
            ..digital_in::DRIVER
        };
        assert_eq!(check(&[&switch(Action::When(pressed))]), Ok(()));
        let second = When {
            field: 1,
            ..pressed
        };
        assert_eq!(
            check(&[&switch(Action::When(second))]),
            Err("digital_in when: reading 1 isn't a boolean".into())
        );

        let closer = When {
            field: 0,
            watch: Watch::Passes {
                compare: Some(Compare::Below),
                changed_by: None,
                start: 20,
            },
        };
        assert_eq!(
            check(&[&switch(Action::When(closer))]),
            Err("digital_in when: reading 0 isn't a number with a range".into())
        );
        assert_eq!(
            with_only(Action::When(closer), &[Slot::Socket]),
            Err("pulse_echo try: it waits to pass a limit slot it hasn't".into())
        );
        assert_eq!(
            with_only(Action::When(closer), &[Slot::Socket, Slot::Limit]),
            Ok(())
        );
        let chosen = When {
            watch: Watch::Passes {
                compare: None,
                changed_by: Some(ChangedBy::Unit),
                start: 20,
            },
            ..closer
        };
        assert_eq!(
            with_only(Action::When(chosen), &[Slot::Socket, Slot::Limit]),
            Err("pulse_echo try: it chooses above or below with a compare slot it hasn't".into())
        );
        assert_eq!(
            with_only(
                Action::When(chosen),
                &[Slot::Socket, Slot::Limit, Slot::Compare]
            ),
            Err("pulse_echo try: it is changed by a unit slot it hasn't".into())
        );
        let all = &[Slot::Socket, Slot::Limit, Slot::Compare, Slot::Unit];
        assert_eq!(with_only(Action::When(chosen), all), Ok(()));
        for slot in [Slot::Limit, Slot::Compare] {
            let slots: &'static [Slot] = Box::leak(Box::new([Slot::Socket, slot]));
            let extra = Driver {
                actions: Box::leak(Box::new([("when", Action::When(pressed), slots)])),
                ..digital_in::DRIVER
            };
            assert_eq!(
                check(&[&extra]),
                Err(format!(
                    "digital_in when: only a block that waits to pass a limit has a {} slot",
                    slot.name()
                ))
            );
        }
        let far = When {
            watch: Watch::Passes {
                compare: Some(Compare::Below),
                changed_by: None,
                start: 400,
            },
            ..closer
        };
        assert_eq!(
            with_only(Action::When(far), &[Slot::Socket, Slot::Limit]),
            Err(
                "pulse_echo try: its limit starts outside Span { least: 0, most: 350, rearm: 2 }"
                    .into()
            )
        );

        let unranged: &'static [Field] = Box::leak(Box::new([Field {
            range: None,
            ..pulse_echo::DRIVER.readings[0]
        }]));
        let ranger = Driver {
            readings: unranged,
            actions: Box::leak(Box::new([(
                "when",
                Action::When(closer),
                &[Slot::Socket, Slot::Limit][..],
            )])),
            ..pulse_echo::DRIVER
        };
        assert_eq!(
            check(&[&ranger]),
            Err("pulse_echo when: reading 0 isn't a number with a range".into())
        );
    }

    #[test]
    fn what_a_driver_s_blocks_say_before_anything_is_sent_is_short_and_plain() {
        let errors: Vec<ZonkError> = every_error().into_iter().map(ZonkError::from).collect();
        assert_eq!(errors.len(), 1, "the servo's angle");
        assert_eq!(errors[0].code(), "servo_angle_unknown");
        assert_eq!(
            errors[0].message(),
            "I don't know which way the servo points yet. Turn it to an angle first, then ask."
        );
        zonk_errors::testing::check_every(&errors, &zonk_engine::CHOSEN_NAMES);
    }

    #[test]
    fn a_signal_s_type_picks_its_driver_and_a_wrong_one_says_what_there_is() {
        let read = |text: &str| read_signal("lamp", toml::from_str(text).unwrap());
        let (driver, signal) = read("type = \"digital_out\"\npin = 2").unwrap();
        assert_eq!((driver.kind, signal.wire()), ("digital_out", Wire::Second));
        let fault = |text: &str| match read(text) {
            Err(Fault::NotToml(said)) => said,
            other => panic!("{other:?}"),
        };
        assert_eq!(fault("pin = 1"), "signal lamp: missing field `type`");
        assert_eq!(
            fault("type = 3\npin = 1"),
            "signal lamp: invalid type: integer, expected a string for `type`"
        );
        assert_eq!(
            fault("type = \"laser\"\npin = 1"),
            "signal lamp: unknown variant `laser`, expected one of `digital_out`, `digital_in`, \
             `tone`, `pulse_echo`, `analog`, `dht`, `text_screen`, `servo`, `led_strip`"
        );
        assert!(
            fault("type = \"digital_out\"").contains("missing field `pin`"),
            "{}",
            fault("type = \"digital_out\"")
        );
        assert!(
            fault("type = \"digital_out\"\npin = 1\nleds = 3").contains("unknown field `leds`")
        );
        assert_eq!(
            fault("type = \"digital_out\"\npin = \"one\""),
            "signal lamp: pin: invalid type: string \"one\", expected u8"
        );
        assert_eq!(
            read("type = \"digital_out\"\npin = 3").unwrap_err(),
            Fault::BadPin {
                signal: "lamp".into(),
                pin: 3
            }
        );
    }

    #[test]
    fn a_part_that_reads_nothing_says_so_and_needs_nothing_to_be_safe() {
        struct Quiet;
        impl Part for Quiet {
            fn socket(&self) -> &str {
                "D5"
            }
            fn act(&mut self, _act: Act) -> Result<(), ZonkError> {
                Ok(())
            }
        }
        let mut quiet = Quiet;
        quiet.act(Act::Silence).unwrap();
        assert_eq!(quiet.read(), Err(wrong_part("D5")));
        assert!(!quiet.is_sensor());
        assert_eq!(quiet.make_safe(), Ok(()));
    }
}
