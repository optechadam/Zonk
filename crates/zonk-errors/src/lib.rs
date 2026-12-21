//! The one error type used by every part of Zonk.
//!
//! [`ZonkError::message`] is for the kid. The `Display` text is for the log.
//!
//! Errors are moving out of [`ZonkError`]'s own list into one type for each area, in the crate
//! that owns it. Each implements [`Problem`] and travels inside [`ZonkError::Area`].

use std::{fmt, sync::Arc};

use thiserror::Error;

/// What kind of failure an error is. The web server gives each kind its own status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Something to fix in the blocks, a name, a setting or what was asked for.
    Mistake,
    /// What was asked for isn't there.
    Missing,
    /// Something else got there first, such as another page or a running project.
    Clash,
    /// The class code is needed first.
    LoginNeeded,
    /// The Pi is locked, because its settings couldn't be read.
    Locked,
    /// Too many wrong tries, for now.
    TooManyTries,
    /// Something on the Pi itself failed.
    PiFailed,
}

/// What every error says, whichever area it comes from. Its `Display` text is the log text,
/// which starts with its code, and its `source` is the cause.
pub trait Problem: std::error::Error + Send + Sync + 'static {
    /// The short name for this kind of error, such as `sensor_no_echo`. Pages and the log use
    /// it, so it never changes.
    fn code(&self) -> &'static str;
    /// What happened and what to try, in words a 10 year old can read.
    fn message(&self) -> String;
    /// What kind of failure it is.
    fn kind(&self) -> Kind;
}

/// An error from one area, shared cheaply between the threads and pages that see it.
#[derive(Clone)]
pub struct AreaError(Arc<dyn Problem>);

impl fmt::Debug for AreaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0, formatter)
    }
}

impl fmt::Display for AreaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&*self.0, formatter)
    }
}

impl std::error::Error for AreaError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.0.source()
    }
}

/// Two errors are the same when their codes and log text are, whatever caused them.
impl PartialEq for AreaError {
    fn eq(&self, other: &Self) -> bool {
        self.0.code() == other.0.code() && self.0.to_string() == other.0.to_string()
    }
}

impl Eq for AreaError {}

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
    /// A temperature and humidity sensor gave no good reading several times in a row.
    #[error("climate_no_answer socket={socket} misses={misses}")]
    ClimateNoAnswer {
        /// The name printed on the board.
        socket: String,
        /// Failed readings in a row.
        misses: u32,
    },
    /// A screen on the I2C bus doesn't answer.
    #[error("screen_missing socket={socket}")]
    ScreenMissing {
        /// The name printed on the board.
        socket: String,
    },
    /// A block sets a backlight color, but the screen has no color backlight.
    #[error("no_backlight socket={socket}")]
    NoBacklight {
        /// The name printed on the board.
        socket: String,
    },
    /// The analog and I2C sockets can't be reached.
    #[error("bus_unavailable detail={detail:?}")]
    BusUnavailable {
        /// What the system reported.
        detail: String,
    },
    /// The Pi's PWM, which a servo needs, isn't turned on. It is, once the Pi restarts after
    /// Zonk is installed.
    #[error("pwm_off socket={socket} detail={detail:?}")]
    PwmOff {
        /// The name printed on the board.
        socket: String,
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
    /// A block asked for a servo's angle before the project turned it.
    #[error("servo_angle_unknown")]
    ServoAngleUnknown,
    /// A block in a space for another type.
    #[error("wrong_type needs={needs} found={found}")]
    WrongType {
        /// The type the space needs: number, string or boolean.
        needs: String,
        /// The type of the block in it.
        found: String,
    },
    /// Booleans put in order with <, ≤, ≥ or >.
    #[error("cannot_order")]
    CannotOrder,
    /// A variable that isn't a number, changed by an amount.
    #[error("change_not_number variable={variable:?} kind={kind}")]
    ChangeNotNumber {
        /// The variable's name.
        variable: String,
        /// Its type.
        kind: String,
    },
    /// A string that isn't a number, turned into one.
    #[error("not_a_number text={text:?}")]
    NotANumber {
        /// The start of the string.
        text: String,
    },
    /// An answer typed for "ask for a number" that isn't one. It asks again.
    #[error("answer_not_a_number text={text:?}")]
    AnswerNotANumber {
        /// The start of the answer.
        text: String,
    },
    /// A string longer than Zonk can hold.
    #[error("string_too_long most={most}")]
    StringTooLong {
        /// The most letters a string can have.
        most: usize,
    },
    /// A block uses a function that the project doesn't have.
    #[error("unknown_function")]
    UnknownFunction,
    /// A function is used, but nothing is built under its function block.
    #[error("function_has_no_blocks function={function:?}")]
    FunctionHasNoBlocks {
        /// The function's name.
        function: String,
    },
    /// Two function blocks make the same function.
    #[error("function_twice function={function:?}")]
    FunctionTwice {
        /// The function's name.
        function: String,
    },
    /// A function that gives nothing back, used in a space.
    #[error("gives_nothing function={function:?}")]
    GivesNothing {
        /// The function's name.
        function: String,
    },
    /// An input's block outside its own function.
    #[error("input_outside input={input:?} function={function:?}")]
    InputOutside {
        /// The input's name.
        input: String,
        /// The function it belongs to.
        function: String,
    },
    /// A return block that isn't inside a function.
    #[error("return_outside")]
    ReturnOutside,
    /// A "stop this loop" block that isn't inside a loop.
    #[error("stop_loop_outside")]
    StopLoopOutside,
    /// A function that should give something back can reach its end without a return.
    #[error("missing_return function={function:?} kind={kind}")]
    MissingReturn {
        /// The function's name.
        function: String,
        /// The type it gives back.
        kind: String,
    },
    /// A return without a value, in a function that gives one back.
    #[error("return_needs_value function={function:?} kind={kind}")]
    ReturnNeedsValue {
        /// The function's name.
        function: String,
        /// The type it gives back.
        kind: String,
    },
    /// A return with a value, in a function that gives nothing back.
    #[error("return_has_value function={function:?}")]
    ReturnHasValue {
        /// The function's name.
        function: String,
    },
    /// Functions running inside each other, deeper than Zonk allows.
    #[error("too_deep most={most}")]
    TooDeep {
        /// The most functions that can run inside each other.
        most: usize,
    },
    /// No project has this ID.
    #[error("project_missing")]
    ProjectMissing,
    /// That checkpoint isn't kept any more.
    #[error("checkpoint_missing")]
    CheckpointMissing,
    /// Another project has this name.
    #[error("name_taken name={name:?}")]
    NameTaken {
        /// The name.
        name: String,
    },
    /// A name is empty or too long.
    #[error("bad_name most={most}")]
    BadName {
        /// The most letters a name can have.
        most: usize,
    },
    /// The Pi keeps no more projects than this.
    #[error("too_many_projects most={most}")]
    TooManyProjects {
        /// The most projects.
        most: usize,
    },
    /// A file couldn't be read or written.
    #[error("storage_failed detail={detail:?}")]
    StorageFailed {
        /// What the system reported.
        detail: String,
    },
    /// The SD card is full.
    #[error("storage_full detail={detail:?}")]
    StorageFull {
        /// What the system reported.
        detail: String,
    },
    /// Someone else changed the project since this page opened it.
    #[error("project_changed")]
    ProjectChanged,
    /// Another page is editing the project.
    #[error("open_elsewhere")]
    OpenElsewhere,
    /// A newer Zonk made the project.
    #[error("project_newer format={format}")]
    ProjectNewer {
        /// The format it is saved in.
        format: u32,
    },
    /// A newer Zonk made a project in the trash, so it can't be brought back without losing parts.
    #[error("trashed_project_newer format={format}")]
    TrashedProjectNewer {
        /// The format it is saved in.
        format: u32,
    },
    /// Another project has a lease on the socket.
    #[error("socket_leased socket={socket} module={module:?} project={project:?}")]
    SocketLeased {
        /// The project that has it.
        project: String,
        /// What is plugged in there.
        module: String,
        /// The socket.
        socket: String,
    },
    /// As many projects as possible are running.
    #[error("too_many_running most={most}")]
    TooManyRunning {
        /// The most projects at once.
        most: usize,
    },
    /// The project starts with the Pi, but there is no version to start yet.
    #[error("never_run")]
    NeverRun,
    /// A project couldn't start when the Pi turned on.
    #[error("not_started project={project:?} reason=[{reason}]")]
    NotStarted {
        /// The project.
        project: String,
        /// Why not.
        reason: Box<Self>,
    },
    /// Nothing was started with the Pi, because Zonk had just ended twice by itself.
    #[error("starts_skipped projects={projects:?}")]
    StartsSkipped {
        /// The projects that would have started.
        projects: String,
    },
    /// Two projects that start with the Pi need the same socket.
    #[error("start_clash project={project:?} module={module:?} socket={socket}")]
    StartClash {
        /// The project that gets it.
        project: String,
        /// What is plugged in there.
        module: String,
        /// The socket.
        socket: String,
    },
    /// A project that starts with the Pi uses a socket that a later one needs too.
    #[error("start_blocked project={project:?} module={module:?} socket={socket}")]
    StartBlocked {
        /// The project that won't start.
        project: String,
        /// What is plugged in there.
        module: String,
        /// The socket.
        socket: String,
    },
    /// The order asked for doesn't name exactly the projects that start with the Pi.
    #[error("starts_changed")]
    StartsChanged,
    /// A running project stopped because of a bug in Zonk.
    #[error("run_broke")]
    RunBroke,
    /// The settings can't be read, so nobody knows whether there is a class code.
    #[error("class_code_unknown")]
    ClassCodeUnknown,
    /// The class code was wrong.
    #[error("wrong_code")]
    WrongCode,
    /// Too many wrong class codes in a row.
    #[error("too_many_guesses seconds={seconds}")]
    TooManyGuesses {
        /// How long to wait.
        seconds: u64,
    },
    /// The page needs the class code first.
    #[error("not_logged_in")]
    NotLoggedIn,
    /// A web request that the editor would never send.
    #[error("bad_request detail={detail:?}")]
    BadRequest {
        /// What was wrong with it.
        detail: String,
    },
    /// The web page can't be served.
    #[error("web_unavailable port={port} detail={detail:?}")]
    WebUnavailable {
        /// The port it should be on.
        port: u16,
        /// What the system reported.
        detail: String,
    },
    /// A settings file has a mistake in it.
    #[error("bad_settings file={file:?} detail={detail:?}")]
    BadSettings {
        /// The file.
        file: String,
        /// What to fix.
        detail: String,
    },
    /// The Pi's name in the settings can't be used on a network.
    #[error("bad_pi_name name={name:?}")]
    BadPiName {
        /// The name.
        name: String,
    },
    /// A typed command wasn't understood.
    #[error("bad_command hint={hint:?}")]
    BadCommand {
        /// What to type instead, shown as it is. Never what the system said.
        hint: String,
    },
    /// Zonk found itself in a state its own code should never reach, such as a sensor giving the
    /// wrong kind of reading. A bug in Zonk, never the project's fault.
    #[error("internal detail={detail:?}")]
    Internal {
        /// What went wrong, for whoever fixes Zonk.
        detail: String,
    },
    /// Ctrl+C couldn't be set up to stop Zonk safely.
    #[error("ctrl_c_unavailable detail={detail:?}")]
    CtrlCUnavailable {
        /// What the system said.
        detail: String,
    },
    /// There was no terminal to ask for a password in.
    #[error("no_password_prompt detail={detail:?}")]
    NoPasswordPrompt {
        /// What the system said.
        detail: String,
    },
    /// Text couldn't be shown.
    #[error("print_failed detail={detail:?}")]
    PrintFailed {
        /// What the system reported.
        detail: String,
    },
    /// An error from one area, with its own type.
    #[error(transparent)]
    Area(AreaError),
}

/// Any area's error becomes a `ZonkError` with `?`.
impl<P: Problem> From<P> for ZonkError {
    fn from(problem: P) -> Self {
        Self::Area(AreaError(Arc::new(problem)))
    }
}

impl ZonkError {
    /// The short name for this kind of error, such as `sensor_no_echo`. Pages and the log use
    /// it, so it never changes. It is also the first word of the `Display` text.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Area(area) => area.0.code(),
            Self::GpioUnavailable { .. } => "gpio_unavailable",
            Self::UnknownSocket { .. } => "unknown_socket",
            Self::SocketBusy { .. } => "socket_busy",
            Self::PinFailed { .. } => "pin_failed",
            Self::OutputNotSafe { .. } => "output_not_safe",
            Self::SensorNoEcho { .. } => "sensor_no_echo",
            Self::SensorTooLate { .. } => "sensor_too_late",
            Self::ClimateNoAnswer { .. } => "climate_no_answer",
            Self::ScreenMissing { .. } => "screen_missing",
            Self::NoBacklight { .. } => "no_backlight",
            Self::BusUnavailable { .. } => "bus_unavailable",
            Self::PwmOff { .. } => "pwm_off",
            Self::BadModule { .. } => "bad_module",
            Self::ProjectUnreadable { .. } => "project_unreadable",
            Self::ProjectTooBig { .. } => "project_too_big",
            Self::StackTooLong { .. } => "stack_too_long",
            Self::NothingToStart => "nothing_to_start",
            Self::EmptySlot => "empty_slot",
            Self::UnknownBlock { .. } => "unknown_block",
            Self::UnknownChoice { .. } => "unknown_choice",
            Self::WrongSocket { .. } => "wrong_socket",
            Self::SocketShared { .. } => "socket_shared",
            Self::MissingTune => "missing_tune",
            Self::BadTune { .. } => "bad_tune",
            Self::BadMorse { .. } => "bad_morse",
            Self::DividedByZero => "divided_by_zero",
            Self::ServoAngleUnknown => "servo_angle_unknown",
            Self::WrongType { .. } => "wrong_type",
            Self::CannotOrder => "cannot_order",
            Self::ChangeNotNumber { .. } => "change_not_number",
            Self::NotANumber { .. } => "not_a_number",
            Self::AnswerNotANumber { .. } => "answer_not_a_number",
            Self::StringTooLong { .. } => "string_too_long",
            Self::UnknownFunction => "unknown_function",
            Self::FunctionHasNoBlocks { .. } => "function_has_no_blocks",
            Self::FunctionTwice { .. } => "function_twice",
            Self::GivesNothing { .. } => "gives_nothing",
            Self::InputOutside { .. } => "input_outside",
            Self::ReturnOutside => "return_outside",
            Self::StopLoopOutside => "stop_loop_outside",
            Self::MissingReturn { .. } => "missing_return",
            Self::ReturnNeedsValue { .. } => "return_needs_value",
            Self::ReturnHasValue { .. } => "return_has_value",
            Self::TooDeep { .. } => "too_deep",
            Self::ProjectMissing => "project_missing",
            Self::CheckpointMissing => "checkpoint_missing",
            Self::NameTaken { .. } => "name_taken",
            Self::BadName { .. } => "bad_name",
            Self::TooManyProjects { .. } => "too_many_projects",
            Self::StorageFailed { .. } => "storage_failed",
            Self::StorageFull { .. } => "storage_full",
            Self::ProjectChanged => "project_changed",
            Self::OpenElsewhere => "open_elsewhere",
            Self::ProjectNewer { .. } => "project_newer",
            Self::TrashedProjectNewer { .. } => "trashed_project_newer",
            Self::SocketLeased { .. } => "socket_leased",
            Self::TooManyRunning { .. } => "too_many_running",
            Self::NeverRun => "never_run",
            Self::NotStarted { .. } => "not_started",
            Self::StartsSkipped { .. } => "starts_skipped",
            Self::StartClash { .. } => "start_clash",
            Self::StartBlocked { .. } => "start_blocked",
            Self::StartsChanged => "starts_changed",
            Self::RunBroke => "run_broke",
            Self::ClassCodeUnknown => "class_code_unknown",
            Self::WrongCode => "wrong_code",
            Self::TooManyGuesses { .. } => "too_many_guesses",
            Self::NotLoggedIn => "not_logged_in",
            Self::BadRequest { .. } => "bad_request",
            Self::WebUnavailable { .. } => "web_unavailable",
            Self::BadSettings { .. } => "bad_settings",
            Self::BadPiName { .. } => "bad_pi_name",
            Self::BadCommand { .. } => "bad_command",
            Self::Internal { .. } => "internal",
            Self::CtrlCUnavailable { .. } => "ctrl_c_unavailable",
            Self::NoPasswordPrompt { .. } => "no_password_prompt",
            Self::PrintFailed { .. } => "print_failed",
        }
    }

    /// What kind of failure it is.
    #[must_use]
    pub fn kind(&self) -> Kind {
        match self {
            Self::Area(area) => area.0.kind(),
            // A project that couldn't start with the Pi failed for the same reason as its cause.
            Self::NotStarted { reason, .. } => reason.kind(),
            Self::NotLoggedIn | Self::WrongCode => Kind::LoginNeeded,
            Self::ClassCodeUnknown => Kind::Locked,
            Self::TooManyGuesses { .. } => Kind::TooManyTries,
            Self::ProjectMissing | Self::CheckpointMissing => Kind::Missing,
            Self::ProjectChanged
            | Self::OpenElsewhere
            | Self::NameTaken { .. }
            | Self::SocketLeased { .. }
            | Self::StartsChanged
            | Self::TooManyRunning { .. }
            | Self::SocketBusy { .. }
            | Self::StartClash { .. }
            | Self::StartBlocked { .. } => Kind::Clash,
            // Nothing a page sends can cause these: the parts, the card, the settings or Zonk
            // itself failed.
            Self::GpioUnavailable { .. }
            | Self::PinFailed { .. }
            | Self::OutputNotSafe { .. }
            | Self::SensorNoEcho { .. }
            | Self::SensorTooLate { .. }
            | Self::ClimateNoAnswer { .. }
            | Self::ScreenMissing { .. }
            | Self::BusUnavailable { .. }
            | Self::PwmOff { .. }
            | Self::BadModule { .. }
            | Self::StorageFailed { .. }
            | Self::StorageFull { .. }
            | Self::RunBroke
            | Self::WebUnavailable { .. }
            | Self::BadSettings { .. }
            | Self::BadPiName { .. }
            | Self::Internal { .. }
            | Self::CtrlCUnavailable { .. }
            | Self::NoPasswordPrompt { .. }
            | Self::PrintFailed { .. }
            | Self::StartsSkipped { .. } => Kind::PiFailed,
            // What a page sends can cause these: the blocks, a name or the request needs
            // changing. Listed one by one, so a new error must be given a kind.
            Self::UnknownSocket { .. }
            | Self::NoBacklight { .. }
            | Self::ProjectUnreadable { .. }
            | Self::ProjectTooBig { .. }
            | Self::StackTooLong { .. }
            | Self::NothingToStart
            | Self::EmptySlot
            | Self::UnknownBlock { .. }
            | Self::UnknownChoice { .. }
            | Self::WrongSocket { .. }
            | Self::SocketShared { .. }
            | Self::MissingTune
            | Self::BadTune { .. }
            | Self::BadMorse { .. }
            | Self::DividedByZero
            | Self::ServoAngleUnknown
            | Self::WrongType { .. }
            | Self::CannotOrder
            | Self::ChangeNotNumber { .. }
            | Self::NotANumber { .. }
            | Self::AnswerNotANumber { .. }
            | Self::StringTooLong { .. }
            | Self::UnknownFunction
            | Self::FunctionHasNoBlocks { .. }
            | Self::FunctionTwice { .. }
            | Self::GivesNothing { .. }
            | Self::InputOutside { .. }
            | Self::ReturnOutside
            | Self::StopLoopOutside
            | Self::MissingReturn { .. }
            | Self::ReturnNeedsValue { .. }
            | Self::ReturnHasValue { .. }
            | Self::TooDeep { .. }
            | Self::BadName { .. }
            | Self::TooManyProjects { .. }
            | Self::ProjectNewer { .. }
            | Self::TrashedProjectNewer { .. }
            | Self::NeverRun
            | Self::BadRequest { .. }
            | Self::BadCommand { .. } => Kind::Mistake,
        }
    }

    /// The area's error inside, if it is one of type `P`.
    #[must_use]
    pub fn downcast_ref<P: Problem>(&self) -> Option<&P> {
        let Self::Area(area) = self else {
            return None;
        };
        let inside: &(dyn std::error::Error + 'static) = &*area.0;
        inside.downcast_ref()
    }

    /// What happened and what to try, in words a 10 year old can read.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Area(area) => area.0.message(),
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
            Self::ClimateNoAnswer { socket, .. } => format!(
                "I can't hear the temperature sensor on {socket}. Check its cable is pushed in."
            ),
            Self::ScreenMissing { socket } => format!(
                "I can't find the screen on {socket}. Check its cable is pushed in, then try again."
            ),
            Self::NoBacklight { socket } => format!(
                "The screen on {socket} has no color light. Take out the color block, or use the \
                 LCD RGB Backlight screen."
            ),
            Self::PwmOff { socket, .. } => format!(
                "The {socket} socket isn't ready for a servo yet. Restart the Pi once, then try \
                 again."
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
            Self::ServoAngleUnknown => {
                "I don't know which way the servo points yet. Turn it to an angle first, then ask."
                    .into()
            }
            Self::WrongType { needs, found } => format!(
                "This space needs a {needs}, but that block gives a {found}. Swap in a block that gives a {needs}."
            ),
            Self::CannotOrder => {
                "<, ≤, ≥ and > only put numbers or strings in order. Use = or ≠ to compare booleans."
                    .into()
            }
            Self::ChangeNotNumber { variable, kind } => format!(
                "{variable} is a {kind}, so it can't change by an amount. Use a set block instead."
            ),
            Self::NotANumber { text } => format!(
                "I can't turn \"{text}\" into a number. Use \"is it a number?\" to check first."
            ),
            Self::AnswerNotANumber { text } => format!(
                "\"{text}\" isn't a number. Type a number, such as 7, then press Enter."
            ),
            Self::StringTooLong { most } => format!(
                "That string would be longer than {most} letters, which is too long for me. Make it shorter."
            ),
            Self::UnknownFunction => {
                "This block uses a function this project doesn't have. Delete the block, or make the function again."
                    .into()
            }
            Self::FunctionHasNoBlocks { function } => format!(
                "{function} has no function block. Drag it out of the Functions drawer and build under it."
            ),
            Self::FunctionTwice { function } => {
                format!("There are two function blocks for {function}. Delete one of them.")
            }
            Self::GivesNothing { function } => {
                format!("{function} gives nothing back, so it can't go in a space. Put it in a stack.")
            }
            Self::InputOutside { input, function } => format!(
                "{input} is an input of {function}, so it only works inside {function}'s blocks."
            ),
            Self::ReturnOutside => {
                "The return block only works inside a function. Move it under a function block."
                    .into()
            }
            Self::StopLoopOutside => {
                "\"Stop this loop\" only works inside a loop. Move it inside a repeat or forever, \
                 or pick another choice."
                    .into()
            }
            Self::MissingReturn { function, kind } => format!(
                "{function} can reach its end without a return. Put a return with a {kind} at its end."
            ),
            Self::ReturnNeedsValue { function, kind } => format!(
                "{function} gives back a {kind}. Use the return block that has a space for it."
            ),
            Self::ReturnHasValue { function } => format!(
                "{function} gives nothing back. Use the return block without a space."
            ),
            Self::TooDeep { most } => format!(
                "Functions went more than {most} deep, so I stopped this stack. Check each one has a way to stop."
            ),
            Self::ProjectMissing => "I can't find this project. It may have been deleted.".into(),
            Self::CheckpointMissing => {
                "That checkpoint is gone, because newer ones took its place. Pick another one."
                    .into()
            }
            Self::NameTaken { name } => {
                format!("You already have a project called {name}. Try another name.")
            }
            Self::BadName { most } => format!("Give it a name with 1 to {most} letters."),
            Self::TooManyProjects { most } => {
                format!("You have {most} projects, and I can't keep more. Delete one first.")
            }
            Self::StorageFailed { .. } => {
                "I couldn't use the SD card. Keep this page open and tell your teacher.".into()
            }
            Self::StorageFull { .. } => {
                "The SD card is full. Keep this page open and delete a project you don't need."
                    .into()
            }
            Self::ProjectChanged => {
                "This project was changed on another page. I kept your blocks as a checkpoint."
                    .into()
            }
            Self::OpenElsewhere => {
                "This project is open somewhere else. You can look, or take over.".into()
            }
            Self::ProjectNewer { .. } => {
                "This project was made with a newer Zonk. You can look, but not change it.".into()
            }
            Self::TrashedProjectNewer { .. } => {
                "This project was made with a newer Zonk, so it can't come out of the trash here. Update Zonk, then try again."
                    .into()
            }
            Self::SocketLeased {
                project,
                module,
                socket,
            } => format!(
                "{project} is using the {module} on {socket}. Stop it first, or use another socket."
            ),
            Self::TooManyRunning { most } => {
                format!("{most} projects are running already. Stop one first.")
            }
            Self::NeverRun => {
                "Press ZONK! on this project once, so I know which version to start.".into()
            }
            Self::NotStarted { project, reason } => {
                format!("I couldn't start {project}. {}", reason.message())
            }
            Self::StartsSkipped { projects } => format!(
                "I stopped by surprise twice, so I didn't start {projects}. Try them one at a time."
            ),
            Self::StartClash {
                project,
                module,
                socket,
            } => format!(
                "{project} starts first and uses the {module} on {socket}. Only one of them can have it."
            ),
            Self::StartBlocked {
                project,
                module,
                socket,
            } => format!(
                "{project} also starts with the Pi and needs the {module} on {socket}, so it won't start."
            ),
            Self::StartsChanged => {
                "The projects that start with the Pi changed on another page. Here they are again."
                    .into()
            }
            Self::RunBroke => {
                "Something inside me broke, so I stopped this project. Press ZONK! to try again."
                    .into()
            }
            Self::ClassCodeUnknown => {
                "I can't read this Pi's settings, so I'm locked. Ask your teacher to fix them."
                    .into()
            }
            Self::WrongCode => "That isn't the class code. Check it and try again.".into(),
            Self::TooManyGuesses { seconds } => {
                format!("That's a lot of tries. Wait {seconds} seconds, then try again.")
            }
            Self::NotLoggedIn => "Type the class code first.".into(),
            Self::BadRequest { .. } => "I didn't understand this page. Refresh it.".into(),
            Self::WebUnavailable { port, .. } => {
                format!("I can't put the editor on port {port}. Something else may be using it.")
            }
            Self::BadSettings { file, .. } => {
                format!("I can't read the settings in {file}. Ask your teacher to check them.")
            }
            Self::BadPiName { name } => format!(
                "I can't use {name} as this Pi's name. Try letters, numbers and dashes, like zonk-07."
            ),
            Self::BadCommand { hint } => format!("I don't understand that. {hint}"),
            Self::Internal { .. } => {
                "Something inside me went wrong with this block. Press ZONK! to try again.".into()
            }
            Self::CtrlCUnavailable { .. } => {
                "I couldn't set up Ctrl+C to stop me safely. Try the command again.".into()
            }
            Self::NoPasswordPrompt { .. } => {
                "I can't ask for a password here. Put class_code in settings.toml instead.".into()
            }
            Self::PrintFailed { .. } => "I couldn't write in the terminal. Try again.".into(),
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

    /// Makes the list of errors, and a match with an arm for each one listed. The match fails to
    /// compile if an error is left out, so a new error can't miss the tests that check them all.
    macro_rules! every {
        ($($name:ident $({ $($fields:tt)* })?),* $(,)?) => {{
            fn every_one_is_listed(error: &ZonkError) {
                match error {
                    $(ZonkError::$name { .. } => {})*
                }
            }
            let _ = every_one_is_listed;
            vec![$(ZonkError::$name $({ $($fields)* })?),*]
        }};
    }

    fn every_error() -> Vec<ZonkError> {
        let (socket, detail) = (|| "D5".to_owned(), || "ERRNO 5".to_owned());
        every![
            GpioUnavailable { detail: detail() },
            UnknownSocket { name: "D7".into() },
            SocketBusy { socket: socket() },
            PinFailed {
                socket: socket(),
                detail: detail(),
            },
            OutputNotSafe { socket: socket() },
            SensorNoEcho {
                socket: socket(),
                misses: 3,
            },
            SensorTooLate { socket: socket() },
            ClimateNoAnswer {
                socket: socket(),
                misses: 5,
            },
            ScreenMissing {
                socket: "I2C".into(),
            },
            NoBacklight {
                socket: "I2C".into(),
            },
            BusUnavailable { detail: detail() },
            PwmOff {
                socket: "PWM".into(),
                detail: detail(),
            },
            BadCommand {
                hint: "Try: zonk test sockets".into(),
            },
            Internal { detail: detail() },
            CtrlCUnavailable { detail: detail() },
            NoPasswordPrompt { detail: detail() },
            PrintFailed { detail: detail() },
            ProjectUnreadable { detail: detail() },
            BadModule {
                file: "lamp.toml".into(),
                detail: detail(),
            },
            ProjectTooBig { detail: detail() },
            StackTooLong { most: 500 },
            ServoAngleUnknown,
            NothingToStart,
            EmptySlot,
            UnknownBlock {
                kind: "mod:x:y".into(),
            },
            UnknownChoice {
                choice: "H9".into(),
            },
            WrongSocket {
                module: "distance sensor".into(),
                socket: socket(),
            },
            SocketShared {
                socket: socket(),
                first: "distance sensor".into(),
                second: "buzzer".into(),
            },
            MissingTune,
            BadTune {
                name: "chorus".into(),
                detail: detail(),
            },
            BadMorse { found: "S".into() },
            DividedByZero,
            WrongType {
                needs: "boolean".into(),
                found: "number".into(),
            },
            CannotOrder,
            ChangeNotNumber {
                variable: "my greeting".into(),
                kind: "string".into(),
            },
            NotANumber {
                text: "twenty letters long…".into(),
            },
            AnswerNotANumber {
                text: "twenty letters long…".into(),
            },
            StringTooLong { most: 10_000 },
            UnknownFunction,
            FunctionHasNoBlocks {
                function: "blink the light slowly".into(),
            },
            FunctionTwice {
                function: "blink the light slowly".into(),
            },
            GivesNothing {
                function: "blink the light slowly".into(),
            },
            InputOutside {
                input: "times".into(),
                function: "blink the light".into(),
            },
            ReturnOutside,
            StopLoopOutside,
            MissingReturn {
                function: "average of two numbers".into(),
                kind: "boolean".into(),
            },
            ReturnNeedsValue {
                function: "average of two numbers".into(),
                kind: "boolean".into(),
            },
            ReturnHasValue {
                function: "blink the light slowly".into(),
            },
            TooDeep { most: 100 },
            ProjectMissing,
            CheckpointMissing,
            NameTaken {
                name: "Motion alarm".into(),
            },
            BadName { most: 40 },
            TooManyProjects { most: 200 },
            StorageFailed { detail: detail() },
            StorageFull { detail: detail() },
            ProjectChanged,
            OpenElsewhere,
            ProjectNewer { format: 2 },
            TrashedProjectNewer { format: 2 },
            SocketLeased {
                project: "Motion alarm".into(),
                module: "distance sensor".into(),
                socket: socket(),
            },
            TooManyRunning { most: 8 },
            NeverRun,
            NotStarted {
                project: "Motion alarm".into(),
                reason: Box::new(ZonkError::NeverRun),
            },
            StartsSkipped {
                projects: "Motion alarm and Doorbell".into(),
            },
            StartClash {
                project: "Motion alarm".into(),
                module: "distance sensor".into(),
                socket: socket(),
            },
            StartBlocked {
                project: "Doorbell".into(),
                module: "buzzer".into(),
                socket: socket(),
            },
            StartsChanged,
            RunBroke,
            ClassCodeUnknown,
            WrongCode,
            TooManyGuesses { seconds: 30 },
            NotLoggedIn,
            BadRequest { detail: detail() },
            WebUnavailable {
                port: 80,
                detail: detail(),
            },
            BadSettings {
                file: "settings.toml".into(),
                detail: detail(),
            },
            BadPiName {
                name: "Ms. Lee's Pi".into(),
            },
            // A tuple variant, written with its field's number.
            Area {
                0: AreaError(Arc::new(sample("the card said no")))
            },
        ]
    }

    /// An area's error, as one in another crate would be.
    #[derive(Debug, Error)]
    #[error("sample_failed detail={detail:?}")]
    struct SampleFailed {
        detail: String,
        #[source]
        cause: std::io::Error,
    }

    impl Problem for SampleFailed {
        fn code(&self) -> &'static str {
            "sample_failed"
        }

        fn message(&self) -> String {
            "I couldn't keep that. Try again in a moment.".into()
        }

        fn kind(&self) -> Kind {
            Kind::PiFailed
        }
    }

    fn sample(detail: &str) -> SampleFailed {
        SampleFailed {
            detail: detail.into(),
            cause: std::io::Error::other("no space left"),
        }
    }

    /// Another area's error, to look for the wrong type.
    #[derive(Debug, Error)]
    #[error("other_failed")]
    struct OtherFailed;

    impl Problem for OtherFailed {
        fn code(&self) -> &'static str {
            "other_failed"
        }

        fn message(&self) -> String {
            "Something else went wrong.".into()
        }

        fn kind(&self) -> Kind {
            Kind::Mistake
        }
    }

    /// Passes an area's error on with `?`, as a caller in another area would.
    fn passed_on() -> Result<(), ZonkError> {
        Ok(Err::<(), _>(sample("the card said no"))?)
    }

    #[test]
    fn an_areas_error_says_what_it_says_inside_a_zonk_error() {
        let error = passed_on().unwrap_err();
        assert_eq!(error.code(), "sample_failed");
        assert_eq!(
            error.message(),
            "I couldn't keep that. Try again in a moment."
        );
        assert_eq!(error.kind(), Kind::PiFailed);
        assert_eq!(
            error.to_string(),
            r#"sample_failed detail="the card said no""#
        );
        let cause = std::error::Error::source(&error).map(ToString::to_string);
        assert_eq!(cause.as_deref(), Some("no space left"));
        assert_eq!(
            error
                .downcast_ref::<SampleFailed>()
                .map(|found| found.detail.as_str()),
            Some("the card said no")
        );
        assert!(error.downcast_ref::<OtherFailed>().is_none());
        let other = ZonkError::from(OtherFailed);
        assert_eq!(
            (other.code(), other.message(), other.to_string()),
            (
                "other_failed",
                "Something else went wrong.".into(),
                "other_failed".into()
            )
        );
        assert!(ZonkError::NeverRun.downcast_ref::<SampleFailed>().is_none());
    }

    #[test]
    fn area_errors_are_the_same_when_their_code_and_log_text_are() {
        let error = ZonkError::from(sample("full"));
        assert_eq!(error.clone(), error);
        assert_eq!(error, ZonkError::from(sample("full")));
        assert_ne!(error, ZonkError::from(sample("gone")));
        assert_ne!(error, ZonkError::from(OtherFailed));
        assert_ne!(error, ZonkError::NeverRun);
        assert!(format!("{error:?}").contains("SampleFailed"));
    }

    #[test]
    fn each_error_has_a_kind() {
        for (error, kind) in [
            (ZonkError::NotLoggedIn, Kind::LoginNeeded),
            (ZonkError::ClassCodeUnknown, Kind::Locked),
            (
                ZonkError::TooManyGuesses { seconds: 30 },
                Kind::TooManyTries,
            ),
            (ZonkError::ProjectMissing, Kind::Missing),
            (ZonkError::ProjectChanged, Kind::Clash),
            (ZonkError::RunBroke, Kind::PiFailed),
            (
                ZonkError::SocketBusy {
                    socket: "D5".into(),
                },
                Kind::Clash,
            ),
            (
                ZonkError::GpioUnavailable {
                    detail: "gone".into(),
                },
                Kind::PiFailed,
            ),
            (
                ZonkError::BadModule {
                    file: "lamp.toml".into(),
                    detail: "odd".into(),
                },
                Kind::PiFailed,
            ),
            (
                ZonkError::Internal {
                    detail: "bug".into(),
                },
                Kind::PiFailed,
            ),
            (
                ZonkError::StartsSkipped {
                    projects: "Doorbell".into(),
                },
                Kind::PiFailed,
            ),
            (
                ZonkError::NotStarted {
                    project: "Doorbell".into(),
                    reason: Box::new(ZonkError::SocketBusy {
                        socket: "D5".into(),
                    }),
                },
                Kind::Clash,
            ),
            (
                ZonkError::NotStarted {
                    project: "Doorbell".into(),
                    reason: Box::new(ZonkError::NeverRun),
                },
                Kind::Mistake,
            ),
            (
                ZonkError::UnknownSocket { name: "D7".into() },
                Kind::Mistake,
            ),
            (ZonkError::EmptySlot, Kind::Mistake),
            (ZonkError::from(OtherFailed), Kind::Mistake),
        ] {
            assert_eq!(error.kind(), kind, "{error}");
        }
    }

    /// The most letters a message can have, so it fits on a phone without scrolling.
    const LONGEST_MESSAGE: usize = 120;

    fn short_enough(message: &str) -> bool {
        message.chars().count() <= LONGEST_MESSAGE
    }

    #[test]
    fn a_message_is_measured_in_letters_not_bytes() {
        let at_most = format!("It is 20 °C. {}", "a".repeat(LONGEST_MESSAGE - 13));
        assert_eq!(at_most.chars().count(), LONGEST_MESSAGE);
        assert!(short_enough(&at_most), "{at_most}");
        assert!(!short_enough(&format!("{at_most}a")));
    }

    #[test]
    fn each_code_is_its_own_and_starts_the_log_text() {
        let mut codes = std::collections::BTreeSet::new();
        for error in every_error() {
            let code = error.code();
            assert!(codes.insert(code), "two errors share {code}");
            assert!(
                code.chars()
                    .all(|letter| letter.is_ascii_lowercase() || letter == '_'),
                "{code}"
            );
            let text = error.to_string();
            assert_eq!(text.split(' ').next(), Some(code), "{text}");
        }
    }

    #[test]
    fn messages_are_short_and_plain() {
        for error in every_error() {
            let message = error.message();
            assert!(short_enough(&message), "too long: {message}");
            for word in TECHNICAL {
                assert!(
                    !message.to_lowercase().contains(word),
                    "{word} in: {message}"
                );
            }
        }
    }

    /// Names a kid or teacher chose, which can start a message as they wrote them.
    const CHOSEN_NAMES: [&str; 6] = [
        "average of two numbers",
        "blink the light",
        "chorus",
        "my greeting",
        "times",
        "Ms. Lee's Pi",
    ];

    #[test]
    fn messages_are_in_sentence_case_with_no_exclamation_marks_but_zonks() {
        for error in every_error() {
            let message = error.message();
            let first = message.chars().next().unwrap_or(' ');
            assert!(
                !first.is_lowercase() || CHOSEN_NAMES.iter().any(|name| message.starts_with(name)),
                "starts in lowercase: {message}"
            );
            assert!(
                !message.replace("ZONK!", "").contains('!'),
                "an exclamation mark: {message}"
            );
        }
    }

    #[test]
    fn log_text_keeps_the_detail() {
        let error = ZonkError::SensorNoEcho {
            socket: "D22".into(),
            misses: 3,
        };
        assert_eq!(error.to_string(), "sensor_no_echo socket=D22 misses=3");
        assert_eq!(error.code(), "sensor_no_echo");
    }
}
