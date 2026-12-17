//! The one error type used by every part of Zonk.
//!
//! [`ZonkError::message`] is for the kid. The `Display` text is for the log.

use thiserror::Error;

/// Everything that can go wrong in Zonk.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ZonkError {
    /// The computer's pins can't be opened.
    #[error("gpio_unavailable detail={detail:?}")]
    GpioUnavailable {
        /// What the system reported.
        detail: String,
    },
    /// No socket has this name.
    #[error("unknown_socket name={name:?}")]
    UnknownSocket {
        /// The name that was asked for.
        name: String,
    },
    /// Another program is using the socket.
    #[error("socket_busy socket={socket}")]
    SocketBusy {
        /// The name printed on the board.
        socket: String,
    },
    /// Reading or changing a socket's pin failed.
    #[error("pin_failed socket={socket} detail={detail:?}")]
    PinFailed {
        /// The name printed on the board.
        socket: String,
        /// What the system reported.
        detail: String,
    },
    /// An output didn't confirm that it is off.
    #[error("output_not_safe socket={socket}")]
    OutputNotSafe {
        /// The name printed on the board.
        socket: String,
    },
    /// A distance sensor didn't answer several times in a row.
    #[error("sensor_no_echo socket={socket} misses={misses}")]
    SensorNoEcho {
        /// The name printed on the board.
        socket: String,
        /// Failed readings in a row.
        misses: u32,
    },
    /// The Pi was too busy to time a distance sensor's echoes.
    #[error("sensor_too_late socket={socket}")]
    SensorTooLate {
        /// The name printed on the board.
        socket: String,
    },
    /// The analog and I2C sockets can't be reached.
    #[error("bus_unavailable detail={detail:?}")]
    BusUnavailable {
        /// What the system reported.
        detail: String,
    },
    /// A module file has a mistake in it.
    #[error("bad_module file={file:?} detail={detail:?}")]
    BadModule {
        /// The file's name.
        file: String,
        /// What to fix.
        detail: String,
    },
    /// A saved project is damaged.
    #[error("project_unreadable detail={detail:?}")]
    ProjectUnreadable {
        /// What was wrong with it.
        detail: String,
    },
    /// A project is over a size limit.
    #[error("project_too_big detail={detail:?}")]
    ProjectTooBig {
        /// The limit it passed.
        detail: String,
    },
    /// One stack has too many blocks.
    #[error("stack_too_long most={most}")]
    StackTooLong {
        /// The most blocks a stack can have.
        most: usize,
    },
    /// No stack can start.
    #[error("nothing_to_start")]
    NothingToStart,
    /// A block is missing something.
    #[error("empty_slot")]
    EmptySlot,
    /// No module has this block.
    #[error("unknown_block kind={kind:?}")]
    UnknownBlock {
        /// The type of block.
        kind: String,
    },
    /// A block has a choice that isn't on its list.
    #[error("unknown_choice choice={choice:?}")]
    UnknownChoice {
        /// What was chosen.
        choice: String,
    },
    /// A module doesn't fit this socket.
    #[error("wrong_socket module={module:?} socket={socket}")]
    WrongSocket {
        /// The module's name.
        module: String,
        /// The socket that was picked.
        socket: String,
    },
    /// Two modules are set to the same socket.
    #[error("socket_shared socket={socket} first={first:?} second={second:?}")]
    SocketShared {
        /// The socket they share.
        socket: String,
        /// The module that was there first.
        first: String,
        /// The other module.
        second: String,
    },
    /// A block plays a tune that was deleted.
    #[error("missing_tune")]
    MissingTune,
    /// A tune can't be read.
    #[error("bad_tune name={name:?} detail={detail:?}")]
    BadTune {
        /// The tune's name.
        name: String,
        /// The part that was wrong.
        detail: String,
    },
    /// Morse code has something else in it.
    #[error("bad_morse found={found:?}")]
    BadMorse {
        /// What was found.
        found: String,
    },
    /// A block divided by zero.
    #[error("divided_by_zero")]
    DividedByZero,
    /// A typed command wasn't understood.
    #[error("bad_command detail={detail:?}")]
    BadCommand {
        /// What was wrong with it.
        detail: String,
    },
    /// Text couldn't be shown.
    #[error("print_failed detail={detail:?}")]
    PrintFailed {
        /// What the system reported.
        detail: String,
    },
}

impl ZonkError {
    /// What happened and what to try, in words a 10 year old can read.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::GpioUnavailable { .. } => {
                "I can't reach the sockets. Is the green board pushed all the way onto the Pi?"
                    .into()
            }
            Self::UnknownSocket { name } => {
                format!("I don't have a socket called {name}. Check the name printed on the board.")
            }
            Self::SocketBusy { socket } => {
                format!("Something else is using {socket}. Stop it first, then try again.")
            }
            Self::PinFailed { socket, .. } => {
                format!("I lost touch with {socket}. Unplug it, plug it back in and try again.")
            }
            Self::OutputNotSafe { socket } => {
                format!("I couldn't turn off {socket}. Unplug it, then turn the Pi off and on.")
            }
            Self::SensorNoEcho { socket, .. } => {
                format!("I can't hear the distance sensor on {socket}. Is it plugged in?")
            }
            Self::SensorTooLate { socket } => format!(
                "The Pi is too busy to measure distance on {socket}. Try stopping another project."
            ),
            Self::BusUnavailable { .. } => {
                "I can't reach the analog and I2C sockets. Unplug what's in them and try again."
                    .into()
            }
            Self::BadModule { file, .. } => {
                format!("I can't read the module file {file}. Ask your teacher to check it.")
            }
            Self::ProjectUnreadable { .. } => {
                "I can't read this project. Try going back to an earlier copy.".into()
            }
            Self::ProjectTooBig { .. } => {
                "This project is too big for me. Try splitting it into two projects.".into()
            }
            Self::StackTooLong { most } => format!(
                "One stack has more than {most} blocks. Split it, and use a message to join the parts."
            ),
            Self::NothingToStart => "Add a \"when started\" block so I know where to begin.".into(),
            Self::EmptySlot => "This block has an empty space. Fill it in, then try again.".into(),
            Self::UnknownBlock { .. } => {
                "I don't know this block. Its module may be missing. Ask your teacher.".into()
            }
            Self::UnknownChoice { choice } => {
                format!("I don't know what {choice} means on this block. Pick again from the list.")
            }
            Self::WrongSocket { module, socket } => {
                format!("The {module} can't use {socket}. Pick another socket on this block.")
            }
            Self::SocketShared {
                socket,
                first,
                second,
            } => format!(
                "The {first} and the {second} are both on {socket}. Move one to another socket."
            ),
            Self::MissingTune => "I can't find this tune. Pick another one on the block.".into(),
            Self::BadTune { name, .. } => {
                format!("I can't play the tune {name}. Open it and check its notes.")
            }
            Self::BadMorse { found } => {
                format!("{found} isn't Morse code. Use dots, dashes, spaces and slashes.")
            }
            Self::DividedByZero => "I can't divide by zero. Check the number after the ÷.".into(),
            Self::BadCommand { detail } => format!("I don't understand that. {detail}"),
            Self::PrintFailed { .. } => "I couldn't show the answer. Try again.".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TECHNICAL: [&str; 8] = [
        "gpio",
        "error",
        "errno",
        "failed",
        "invalid",
        "null",
        "timeout",
        "exception",
    ];

    fn every_error() -> Vec<ZonkError> {
        let (socket, detail) = (|| "D5".to_owned(), || "ERRNO 5".to_owned());
        vec![
            ZonkError::GpioUnavailable { detail: detail() },
            ZonkError::UnknownSocket { name: "D7".into() },
            ZonkError::SocketBusy { socket: socket() },
            ZonkError::PinFailed {
                socket: socket(),
                detail: detail(),
            },
            ZonkError::OutputNotSafe { socket: socket() },
            ZonkError::SensorNoEcho {
                socket: socket(),
                misses: 3,
            },
            ZonkError::SensorTooLate { socket: socket() },
            ZonkError::BusUnavailable { detail: detail() },
            ZonkError::BadCommand {
                detail: "Try: zonk test sockets".into(),
            },
            ZonkError::PrintFailed { detail: detail() },
            ZonkError::ProjectUnreadable { detail: detail() },
            ZonkError::BadModule {
                file: "lamp.toml".into(),
                detail: detail(),
            },
            ZonkError::ProjectTooBig { detail: detail() },
            ZonkError::StackTooLong { most: 500 },
            ZonkError::NothingToStart,
            ZonkError::EmptySlot,
            ZonkError::UnknownBlock {
                kind: "mod:x:y".into(),
            },
            ZonkError::UnknownChoice {
                choice: "H9".into(),
            },
            ZonkError::WrongSocket {
                module: "distance sensor".into(),
                socket: socket(),
            },
            ZonkError::SocketShared {
                socket: socket(),
                first: "distance sensor".into(),
                second: "buzzer".into(),
            },
            ZonkError::MissingTune,
            ZonkError::BadTune {
                name: "chorus".into(),
                detail: detail(),
            },
            ZonkError::BadMorse { found: "S".into() },
            ZonkError::DividedByZero,
        ]
    }

    #[test]
    fn messages_are_short_and_plain() {
        for error in every_error() {
            let message = error.message();
            assert!(message.len() <= 120, "too long: {message}");
            for word in TECHNICAL {
                assert!(
                    !message.to_lowercase().contains(word),
                    "{word} in: {message}"
                );
            }
        }
    }

    #[test]
    fn log_text_keeps_the_detail() {
        let error = ZonkError::SensorNoEcho {
            socket: "D22".into(),
            misses: 3,
        };
        assert_eq!(error.to_string(), "sensor_no_echo socket=D22 misses=3");
    }
}
