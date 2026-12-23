//! Connects the parts a project uses to a board, so the engine can use them by number.

use zonk_board::{
    Air, Board, HardwareError, Input, InputSettings, Output, Place, Rgb, Screen, ScreenSettings,
    Sensor, Servo, SocketId, Strip, Tone, Wire,
};
use zonk_engine::{Act, Device, DeviceId, Devices, Reading, Value};
use zonk_errors::ZonkError;
use zonk_modules::{Modules, Signal};

/// A project's devices, ready to use. Dropping it turns them off and frees their sockets.
pub struct Connected(Vec<Part>);

struct Part {
    socket: String,
    kind: Kind,
}

enum Kind {
    Output(Box<dyn Output>),
    Input(Box<dyn Input>),
    Tone(Box<dyn Tone>),
    Distance(Box<dyn Sensor<f64>>),
    Analog(Box<dyn Sensor<f64>>),
    Climate(Box<dyn Sensor<Air>>),
    Screen(Box<dyn Screen>),
    Servo(Box<dyn Servo>),
    /// A strip of LEDs, and the color each one shows now, so one can change and the rest stay.
    Strip(Box<dyn Strip>, Vec<Rgb>),
}

impl Connected {
    /// Takes everything the project uses. If one thing can't be taken, none are kept.
    pub fn new(
        devices: &[Device],
        modules: &Modules,
        board: &dyn Board,
    ) -> Result<Self, ZonkError> {
        let parts = devices.iter().map(|device| {
            let signal = modules
                .signal(&device.module, &device.signal)
                .ok_or_else(|| wrong_part(&device.socket))?;
            let socket: SocketId = device.socket.parse()?;
            let place = |wire| Place::new(socket, wire);
            Ok(Part {
                socket: device.socket.clone(),
                kind: match signal {
                    Signal::Output(wire) => Kind::Output(board.output(&place(wire))?),
                    Signal::Input { wire, pull, invert } => {
                        Kind::Input(board.input(&place(wire), InputSettings { pull, invert })?)
                    }
                    Signal::Tone(wire) => Kind::Tone(board.tone(&place(wire))?),
                    Signal::PulseEcho(wire) => Kind::Distance(board.distance(&place(wire))?),
                    Signal::Analog(wire) => Kind::Analog(board.analog(&place(wire))?),
                    Signal::Climate(wire) => Kind::Climate(board.climate(&place(wire))?),
                    Signal::TextScreen { backlight } => Kind::Screen(
                        board.screen(&place(Wire::First), ScreenSettings { backlight })?,
                    ),
                    Signal::Servo(wire) => Kind::Servo(board.servo(&place(wire))?),
                    Signal::Strip { wire, leds } => Kind::Strip(
                        board.strip(&place(wire), leds)?,
                        vec![Rgb::OFF; usize::from(leds)],
                    ),
                },
            })
        });
        parts.collect::<Result<_, _>>().map(Self)
    }

    fn part(&mut self, device: DeviceId) -> Result<&mut Part, ZonkError> {
        self.0
            .get_mut(device.index())
            .ok_or_else(|| wrong_part("?"))
    }
}

impl Devices for Connected {
    fn act(&mut self, device: DeviceId, act: Act) -> Result<(), ZonkError> {
        let part = self.part(device)?;
        match (&mut part.kind, act) {
            // Showing text can also find a mistake inside Zonk, so it gives a `ZonkError`.
            (Kind::Screen(screen), Act::Show { line, text }) => screen.show(line, &text),
            (Kind::Output(output), Act::Light(on)) => Ok(output.set(on)?),
            (Kind::Tone(tone), Act::Tone(hz)) => Ok(tone.start(hz)?),
            (Kind::Tone(tone), Act::Silence) => Ok(tone.quiet()?),
            (Kind::Screen(screen), Act::ScreenColor(red, green, blue)) => {
                Ok(screen.color(red, green, blue)?)
            }
            (Kind::Screen(screen), Act::ClearScreen) => Ok(screen.clear()?),
            (Kind::Servo(servo), Act::Angle(degrees)) => Ok(servo.turn(degrees)?),
            (Kind::Servo(servo), Act::Relax) => Ok(servo.relax()?),
            (Kind::Strip(strip, colors), Act::Led { led, color }) => {
                let place = led_place(&part.socket, colors.len(), led)?;
                if let Some(shown) = colors.get_mut(place) {
                    *shown = color;
                }
                Ok(strip.show(colors)?)
            }
            (Kind::Strip(strip, colors), Act::AllLeds(color)) => {
                colors.fill(color);
                Ok(strip.show(colors)?)
            }
            (Kind::Strip(strip, colors), Act::LedsOff) => {
                colors.fill(Rgb::OFF);
                Ok(strip.show(colors)?)
            }
            _ => Err(wrong_part(&part.socket)),
        }
    }

    fn read(&mut self, device: DeviceId) -> Result<Reading, ZonkError> {
        let part = self.part(device)?;
        match &mut part.kind {
            Kind::Input(input) => Ok(Reading::On(input.is_on()?)),
            Kind::Output(output) => Ok(Reading::On(output.is_on()?)),
            Kind::Distance(distance) => Ok(distance
                .latest()?
                .map_or(Reading::NotReady, Reading::Distance)),
            Kind::Analog(analog) => Ok(analog.latest()?.map_or(Reading::NotReady, Reading::Level)),
            Kind::Climate(climate) => Ok(climate
                .latest()?
                .map_or(Reading::NotReady, |Air { celsius, humidity }| {
                    Reading::Air { celsius, humidity }
                })),
            Kind::Tone(_) | Kind::Screen(_) | Kind::Servo(_) | Kind::Strip(..) => {
                Err(wrong_part(&part.socket))
            }
        }
    }

    fn is_sensor(&self, device: DeviceId) -> bool {
        let part = self.0.get(device.index());
        part.is_some_and(|part| {
            matches!(
                part.kind,
                Kind::Input(_) | Kind::Distance(_) | Kind::Analog(_) | Kind::Climate(_)
            )
        })
    }

    fn all_safe(&mut self) -> Result<(), ZonkError> {
        let mut result = Ok(());
        for part in &mut self.0 {
            let done = match &mut part.kind {
                Kind::Output(output) => output.set(false),
                Kind::Tone(tone) => tone.stop(),
                Kind::Screen(screen) => screen.clear(),
                Kind::Servo(servo) => servo.relax(),
                Kind::Strip(strip, colors) => {
                    colors.fill(Rgb::OFF);
                    strip.show(colors)
                }
                Kind::Input(_) | Kind::Distance(_) | Kind::Analog(_) | Kind::Climate(_) => Ok(()),
            };
            let socket = &part.socket;
            result = result.and(done.map_err(|cause| {
                tracing::warn!(%cause, socket, "a part couldn't be made safe");
                ZonkError::from(HardwareError::OutputNotSafe {
                    socket: socket.clone(),
                })
            }));
        }
        result
    }
}

/// Where an LED is in a strip of `leds`, counted from 0 as the blocks count. `NoSuchLed` for a
/// number that isn't a whole number from 0 to one less than `leds`.
fn led_place(socket: &str, leds: usize, led: f64) -> Result<usize, HardwareError> {
    let whole = |number: usize| f64::from(u32::try_from(number).unwrap_or(0));
    // Adding 0 turns -0, which 0 times -1 gives, into 0.
    let led = led + 0.0;
    let place = (0..leds).find(|number| whole(*number).total_cmp(&led).is_eq());
    place.ok_or_else(|| HardwareError::NoSuchLed {
        socket: socket.to_owned(),
        leds: u8::try_from(leds).unwrap_or(u8::MAX),
        asked: Value::Number(led).to_string(),
    })
}

/// The engine and the module files disagree, which only a bug in Zonk can cause.
fn wrong_part(socket: &str) -> ZonkError {
    HardwareError::PinFailed {
        socket: socket.to_owned(),
        detail: "no such part, or it can't do that".into(),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use zonk_board::MemoryBoard;
    use zonk_util::log::logged;

    use super::*;

    const LIGHT: DeviceId = DeviceId::new(0);
    const BUTTON: DeviceId = DeviceId::new(1);
    const BUZZER: DeviceId = DeviceId::new(2);
    const RANGER: DeviceId = DeviceId::new(3);
    const LIGHT_SENSOR: DeviceId = DeviceId::new(4);
    const AIR: DeviceId = DeviceId::new(5);
    const SERVO: DeviceId = DeviceId::new(6);

    fn devices() -> Vec<Device> {
        [
            ("led_button", "light", "D16"),
            ("led_button", "button", "D16"),
            ("buzzer", "sound", "D5"),
            ("distance", "echo", "D22"),
            ("light_sensor", "light", "A0"),
            ("temp_humidity", "air", "D18"),
            ("servo", "arm", "PWM"),
        ]
        .map(|(module, signal, socket)| Device {
            module: module.into(),
            signal: signal.into(),
            socket: socket.into(),
        })
        .to_vec()
    }

    fn connect(board: &MemoryBoard) -> Result<Connected, ZonkError> {
        let modules = Modules::read(&[], &board.sockets());
        Connected::new(&devices(), &modules, board)
    }

    #[test]
    fn each_part_does_its_own_job() {
        let board = MemoryBoard::new();
        let mut connected = connect(&board).unwrap();
        assert_eq!(connected.read(LIGHT), Ok(Reading::On(false)));
        connected.act(LIGHT, Act::Light(true)).unwrap();
        assert_eq!(connected.read(LIGHT), Ok(Reading::On(true)));
        connected.act(BUZZER, Act::Tone(440.0)).unwrap();
        connected.act(BUZZER, Act::Silence).unwrap();
        assert_eq!(board.told(), ["D16 on", "D5 440", "D5 quiet"]);
        assert_eq!(connected.read(BUTTON), Ok(Reading::On(false)));
        assert_eq!(connected.read(RANGER), Ok(Reading::NotReady));
        assert_eq!(connected.read(LIGHT_SENSOR), Ok(Reading::NotReady));
        assert_eq!(connected.read(AIR), Ok(Reading::NotReady));
        board.press("D16", true);
        board.set_distance("D22", Ok(Some(42.0)));
        board.set_level("A0", Ok(Some(63.0)));
        let air = Air {
            celsius: 19.5,
            humidity: 52.0,
        };
        board.set_air("D18", Ok(Some(air)));
        assert_eq!(
            connected.read(AIR),
            Ok(Reading::Air {
                celsius: 19.5,
                humidity: 52.0
            })
        );
        assert!(connected.act(AIR, Act::Light(true)).is_err());
        assert_eq!(connected.read(BUTTON), Ok(Reading::On(true)));
        assert_eq!(connected.read(RANGER), Ok(Reading::Distance(42.0)));
        assert_eq!(connected.read(LIGHT_SENSOR), Ok(Reading::Level(63.0)));
        assert!(connected.act(LIGHT_SENSOR, Act::Light(true)).is_err());
        let sensors = (0..9)
            .map(DeviceId::new)
            .filter(|device| connected.is_sensor(*device));
        assert_eq!(Vec::from_iter(sensors), [BUTTON, RANGER, LIGHT_SENSOR, AIR]);
    }

    #[test]
    fn a_servo_turns_and_goes_limp_when_the_project_is_made_safe() {
        let board = MemoryBoard::new();
        let mut connected = connect(&board).unwrap();
        connected.act(SERVO, Act::Angle(45.0)).unwrap();
        connected.act(SERVO, Act::Relax).unwrap();
        connected.act(SERVO, Act::Angle(170.0)).unwrap();
        assert!(connected.act(SERVO, Act::Light(true)).is_err());
        assert!(connected.read(SERVO).is_err());
        assert!(!connected.is_sensor(SERVO));
        connected.all_safe().unwrap();
        assert_eq!(
            board.told(),
            [
                "PWM 45 degrees",
                "PWM relaxed",
                "PWM 170 degrees",
                "D16 off",
                "D5 stopped",
                "PWM relaxed"
            ]
        );
    }

    #[test]
    fn a_strip_keeps_each_led_s_color_until_it_is_set_again_and_goes_dark_when_made_safe() {
        let board = MemoryBoard::new();
        let modules = Modules::read(&[], &board.sockets());
        let ring = Device {
            module: "led_strip".into(),
            signal: "lights".into(),
            socket: "PWM".into(),
        };
        let mut connected = Connected::new(&[ring], &modules, &board).unwrap();
        let first = DeviceId::new(0);
        let (red, blue) = (Rgb::new(255, 0, 0), Rgb::new(0, 0, 255));
        connected
            .act(
                first,
                Act::Led {
                    led: 0.0,
                    color: red,
                },
            )
            .unwrap();
        connected
            .act(
                first,
                Act::Led {
                    led: 19.0,
                    color: blue,
                },
            )
            .unwrap();
        connected
            .act(
                first,
                Act::Led {
                    led: 0.0,
                    color: blue,
                },
            )
            .unwrap();
        connected.act(first, Act::AllLeds(red)).unwrap();
        connected.act(first, Act::LedsOff).unwrap();
        connected
            .act(
                first,
                Act::Led {
                    led: 3.0,
                    color: red,
                },
            )
            .unwrap();
        assert!(connected.read(first).is_err());
        assert!(!connected.is_sensor(first));
        assert!(connected.act(first, Act::Light(true)).is_err());
        connected.all_safe().unwrap();
        // The blocks don't know how long the strip is, so "all" is every LED it could have.
        let all_red: Vec<String> = (0..255).map(|led| format!("{led} 255 0 0")).collect();
        assert_eq!(
            board.told(),
            [
                "PWM leds 0 255 0 0".to_owned(),
                "PWM leds 0 255 0 0, 19 0 0 255".into(),
                "PWM leds 0 0 0 255, 19 0 0 255".into(),
                format!("PWM leds {}", all_red.join(", ")),
                "PWM leds dark".into(),
                "PWM leds 3 255 0 0".into(),
                "PWM leds dark".into(),
            ]
        );
    }

    #[test]
    fn a_strip_has_no_led_outside_0_to_254_and_says_so() {
        let board = MemoryBoard::new();
        let modules = Modules::read(&[], &board.sockets());
        let ring = Device {
            module: "led_strip".into(),
            signal: "lights".into(),
            socket: "PWM".into(),
        };
        let mut connected = Connected::new(&[ring], &modules, &board).unwrap();
        for (led, says) in [(255.0, "255"), (300.0, "300"), (2.5, "2.5"), (-1.0, "-1")] {
            let error = connected
                .act(
                    DeviceId::new(0),
                    Act::Led {
                        led,
                        color: Rgb::OFF,
                    },
                )
                .unwrap_err();
            assert_eq!(
                error.message(),
                format!("The LEDs on PWM are numbered 0 to 254, so there's no LED {says}.")
            );
            assert_eq!(error.kind(), zonk_errors::Kind::Mistake);
        }
        assert_eq!(board.told(), Vec::<String>::new(), "nothing was shown");
        assert_eq!(led_place("PWM", 255, 254.0), Ok(254));
        assert_eq!(led_place("PWM", 20, 19.0), Ok(19));
        assert!(
            led_place("PWM", 20, 20.0).is_err(),
            "a part file can give a shorter strip"
        );
        assert_eq!(led_place("PWM", 20, 0.0), Ok(0));
        assert_eq!(led_place("PWM", 20, -0.0), Ok(0), "0 times -1 is LED 0 too");
    }

    #[test]
    fn a_part_refuses_what_it_cannot_do() {
        let mut connected = connect(&MemoryBoard::new()).unwrap();
        assert!(connected.act(LIGHT, Act::Tone(440.0)).is_err());
        assert!(connected.act(RANGER, Act::Light(true)).is_err());
        assert!(connected.read(BUZZER).is_err());
        assert!(connected.read(DeviceId::new(9)).is_err());
        let unknown = Device {
            module: "car".into(),
            signal: "horn".into(),
            socket: "D5".into(),
        };
        assert!(Connected::new(&[unknown], &Modules::default(), &MemoryBoard::new()).is_err());
    }

    #[test]
    fn it_is_all_or_nothing_and_frees_its_sockets() {
        let board = MemoryBoard::new();
        let first = connect(&board).unwrap();
        assert_eq!(board.taken().len(), 7);
        let busy = connect(&board).err();
        assert!(
            matches!(
                busy.as_ref().and_then(ZonkError::downcast_ref),
                Some(HardwareError::SocketBusy { .. })
            ),
            "{busy:?}"
        );
        assert_eq!(board.taken().len(), 7);
        drop(first);
        board.break_socket("D22");
        assert!(connect(&board).is_err());
        assert!(
            board.taken().is_empty(),
            "the ones before D22 were given back"
        );
    }

    #[test]
    fn a_socket_the_board_does_not_have_takes_nothing() {
        let board = MemoryBoard::new();
        let modules = Modules::read(&[], &board.sockets());
        let mut devices = devices();
        devices.push(Device {
            module: "buzzer".into(),
            signal: "sound".into(),
            socket: "D99".into(),
        });
        let unknown = Connected::new(&devices, &modules, &board).err();
        assert_eq!(
            unknown.as_ref().and_then(ZonkError::downcast_ref),
            Some(&HardwareError::UnknownSocket { name: "D99".into() })
        );
        assert!(board.taken().is_empty());
    }

    #[test]
    fn a_screen_shows_text_sets_its_color_and_clears_when_made_safe() {
        let board = MemoryBoard::new();
        let modules = Modules::read(&[], &board.sockets());
        let screen = |module: &str| Device {
            module: module.into(),
            signal: "text".into(),
            socket: "I2C".into(),
        };
        let mut plain = Connected::new(&[screen("lcd")], &modules, &board).unwrap();
        let hello = Act::Show {
            line: 2,
            text: "hello".into(),
        };
        plain.act(DeviceId::new(0), hello).unwrap();
        assert_eq!(
            plain.act(DeviceId::new(0), Act::ScreenColor(1, 2, 3)),
            Err(HardwareError::NoBacklight {
                socket: "I2C".into()
            }
            .into())
        );
        assert!(plain.read(DeviceId::new(0)).is_err());
        assert!(!plain.is_sensor(DeviceId::new(0)));
        plain.all_safe().unwrap();
        drop(plain);
        let mut colored = Connected::new(&[screen("lcd_rgb")], &modules, &board).unwrap();
        colored
            .act(DeviceId::new(0), Act::ScreenColor(1, 2, 3))
            .unwrap();
        colored.act(DeviceId::new(0), Act::ClearScreen).unwrap();
        assert!(colored.act(DeviceId::new(0), Act::Light(true)).is_err());
        assert_eq!(
            board.told(),
            [
                "I2C line 2 hello",
                "I2C clear",
                "I2C color 1 2 3",
                "I2C clear"
            ]
        );
    }

    #[test]
    fn making_safe_tries_everything_and_names_what_failed() {
        let board = MemoryBoard::new();
        let mut connected = connect(&board).unwrap();
        connected.all_safe().unwrap();
        assert_eq!(board.told(), ["D16 off", "D5 stopped", "PWM relaxed"]);
        board.break_socket("D16");
        let failed = ZonkError::from(HardwareError::OutputNotSafe {
            socket: "D16".into(),
        });
        let (done, notes) = logged(|| connected.all_safe());
        assert_eq!(done, Err(failed));
        assert!(notes.contains("a part couldn't be made safe"), "{notes}");
        assert!(notes.contains("cause=pin_failed socket=D16"), "{notes}");
        assert_eq!(notes.lines().count(), 1, "{notes}");
        assert_eq!(board.told().last().unwrap(), "PWM relaxed");
        assert_eq!(board.told().len(), 5);
    }
}
