//! Connects the parts a project uses to a board, so the engine can use them by number.

use std::borrow::Cow;

use zonk_board::{Board, HardwareError, Place, SocketId};
use zonk_engine::{Act, Device, DeviceId, Devices, Field, Reading};
use zonk_errors::ZonkError;
use zonk_modules::{Modules, Part};

/// What a part reads, as its driver declares it.
type Fields = Cow<'static, [Field]>;

/// A project's devices, ready to use, each connected by its driver. Dropping it turns them off and
/// frees their sockets.
pub struct Connected(Vec<(Box<dyn Part>, Fields)>);

impl Connected {
    /// Takes everything the project uses. If one thing can't be taken, none are kept.
    pub fn new(
        devices: &[Device],
        modules: &Modules,
        board: &dyn Board,
    ) -> Result<Self, ZonkError> {
        let parts = devices.iter().map(|device| {
            let (driver, signal) = modules
                .signal(&device.module, &device.signal)
                .ok_or_else(|| wrong_part(&device.socket))?;
            let socket: SocketId = device.socket.parse()?;
            let place = Place::new(socket, signal.wire());
            let part = signal.connect(board, &place, device.socket.clone())?;
            Ok((part, driver.readings.clone()))
        });
        parts.collect::<Result<_, ZonkError>>().map(Self)
    }

    fn part(&mut self, device: DeviceId) -> Result<&mut Box<dyn Part>, ZonkError> {
        let found = self.0.get_mut(device.index());
        found.map(|(part, _)| part).ok_or_else(|| wrong_part("?"))
    }
}

impl Devices for Connected {
    fn act(&mut self, device: DeviceId, act: Act) -> Result<(), ZonkError> {
        self.part(device)?.act(act)
    }

    fn read(&mut self, device: DeviceId) -> Result<Reading, ZonkError> {
        self.part(device)?.read()
    }

    fn is_sensor(&self, device: DeviceId) -> bool {
        let part = self.0.get(device.index());
        part.is_some_and(|(part, _)| part.is_sensor())
    }

    fn fields(&self, device: DeviceId) -> &[Field] {
        self.0.get(device.index()).map_or(&[], |(_, fields)| fields)
    }

    fn all_safe(&mut self) -> Result<(), ZonkError> {
        let mut result = Ok(());
        for (part, _) in &mut self.0 {
            let done = part.make_safe();
            let socket = part.socket();
            result = result.and(done.map_err(|cause| {
                tracing::warn!(%cause, socket, "a part couldn't be made safe");
                ZonkError::from(HardwareError::OutputNotSafe {
                    socket: socket.to_owned(),
                })
            }));
        }
        result
    }
}

fn wrong_part(socket: &str) -> ZonkError {
    HardwareError::PinFailed {
        socket: socket.to_owned(),
        detail: "no such part, or it can't do that".into(),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use zonk_board::{Air, MemoryBoard};
    use zonk_engine::Value;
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
        assert_eq!(connected.read(LIGHT), Ok(Reading::truth(false)));
        connected
            .act(LIGHT, Act::new("set", vec![Value::Boolean(true)]))
            .unwrap();
        assert_eq!(connected.read(LIGHT), Ok(Reading::truth(true)));
        connected
            .act(BUZZER, Act::new("tone", vec![Value::number(440.0)]))
            .unwrap();
        connected
            .act(BUZZER, Act::new("quiet", Vec::new()))
            .unwrap();
        assert_eq!(board.told(), ["D16 on", "D5 440", "D5 quiet"]);
        assert_eq!(connected.read(BUTTON), Ok(Reading::truth(false)));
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
        assert_eq!(connected.read(AIR), Ok(Reading::number_list(&[19.5, 52.0])));
        assert!(
            connected
                .act(AIR, Act::new("set", vec![Value::Boolean(true)]))
                .is_err()
        );
        let names = |device| {
            connected
                .fields(device)
                .iter()
                .map(|field| field.name.as_ref())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(AIR), ["celsius", "humidity"]);
        assert_eq!(names(RANGER), ["centimeters"]);
        assert_eq!(names(BUTTON), ["on"]);
        assert!(names(SERVO).is_empty(), "a servo reads nothing");
        assert!(names(DeviceId::new(9)).is_empty(), "no such device");
        assert_eq!(connected.read(BUTTON), Ok(Reading::truth(true)));
        assert_eq!(connected.read(RANGER), Ok(Reading::number(42.0)));
        assert_eq!(connected.read(LIGHT_SENSOR), Ok(Reading::number(63.0)));
        assert!(
            connected
                .act(LIGHT_SENSOR, Act::new("set", vec![Value::Boolean(true)]))
                .is_err()
        );
        let sensors = (0..9)
            .map(DeviceId::new)
            .filter(|device| connected.is_sensor(*device));
        assert_eq!(Vec::from_iter(sensors), [BUTTON, RANGER, LIGHT_SENSOR, AIR]);
    }

    #[test]
    fn a_part_refuses_what_it_cannot_do() {
        let mut connected = connect(&MemoryBoard::new()).unwrap();
        assert!(
            connected
                .act(LIGHT, Act::new("tone", vec![Value::number(440.0)]))
                .is_err()
        );
        assert!(
            connected
                .act(RANGER, Act::new("set", vec![Value::Boolean(true)]))
                .is_err()
        );
        assert!(connected.read(BUZZER).is_err());
        assert!(connected.read(SERVO).is_err());
        assert!(!connected.is_sensor(SERVO));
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
