//! What can be typed after `zonk serve`. It counts for this run only, and more than the settings.

use std::{
    io,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
};

use zonk_errors::{CommandError, ZonkError, words};

use crate::error::ProgramError;

/// How often someone can type two different passwords before Zonk gives up.
const MOST_TRIES: usize = 3;

/// An option that can be typed after a command.
pub struct Flag {
    /// The short way to type it.
    pub short: &'static str,
    /// The long way to type it.
    pub long: &'static str,
    /// What comes after it, if anything.
    pub value: &'static str,
    /// What it does.
    pub about: &'static str,
}

/// The options of `zonk serve`. The help is made from these, and [`Options::read`] knows each.
pub const FLAGS: [Flag; 3] = [
    Flag {
        short: "-c",
        long: "--config",
        value: "<file>",
        about: words::HELP_CONFIG,
    },
    Flag {
        short: "-l",
        long: "--listen",
        value: "<address>",
        about: words::HELP_LISTEN,
    },
    Flag {
        short: "-p",
        long: "--password",
        value: "",
        about: words::HELP_PASSWORD,
    },
];

/// The options of `zonk serve`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// A settings file to use in place of the usual one.
    pub config: Option<PathBuf>,
    /// The network address to listen on.
    pub address: Option<IpAddr>,
    /// The port to listen on.
    pub port: Option<u16>,
    /// Whether to ask for a password, to use in place of the class code in the settings.
    pub password: bool,
}

impl Options {
    /// Reads them. `BadCommand` says what to change.
    pub fn read(words: &[&str]) -> Result<Self, ZonkError> {
        let mut options = Self::default();
        let mut words = words.iter().copied();
        while let Some(word) = words.next() {
            let (name, joined) = match word.split_once('=') {
                Some((name, value)) if name.starts_with("--") => (name, Some(value)),
                _ => (word, None),
            };
            let mut value = || {
                let value = joined.or_else(|| words.next());
                value.ok_or_else(|| wrong(words::type_after(name)))
            };
            let flag = FLAGS
                .iter()
                .find(|flag| flag.short == name || flag.long == name);
            match flag.map(|flag| flag.long) {
                Some("--config") => options.config = Some(value()?.into()),
                Some("--listen") => options.listen(value()?)?,
                Some("--password") if joined.is_none() => options.password = true,
                // Not repeated, because this may be the password.
                Some("--password") => return Err(wrong(words::PASSWORD_BY_ITSELF.into())),
                Some(other) => {
                    return Err(wrong(words::cant_use_yet(other)));
                }
                None if name.starts_with('-') => {
                    return Err(wrong(words::unknown_option(name)));
                }
                None if options.password => return Err(wrong(words::PASSWORD_BY_ITSELF.into())),
                None => return Err(wrong(words::maybe_a_settings_file(word))),
            }
        }
        Ok(options)
    }

    /// Reads an address, a port after a colon, or both.
    fn listen(&mut self, text: &str) -> Result<(), ZonkError> {
        if let Ok(both) = text.parse::<SocketAddr>() {
            (self.address, self.port) = (Some(both.ip()), Some(both.port()));
        } else if let Ok(address) = text.parse() {
            self.address = Some(address);
        } else if let Some(Ok(port)) = text.strip_prefix(':').map(str::parse) {
            self.port = Some(port);
        } else {
            return Err(wrong(words::not_an_address(text)));
        }
        Ok(())
    }
}

/// Asks for a new password twice, so a slip of the finger can't lock everyone out. `prompt` shows
/// a question and gives what was typed.
pub fn ask_password(
    mut prompt: impl FnMut(&str) -> io::Result<String>,
) -> Result<String, ZonkError> {
    let mut ask = |question: &str| {
        prompt(question).map_err(|error| {
            ZonkError::from(ProgramError::NoPasswordPrompt {
                detail: error.to_string(),
            })
        })
    };
    let mut hint = "";
    for _try in 0..MOST_TRIES {
        let password = ask(&[hint, words::PICK_A_PASSWORD].concat())?;
        // An empty class code in the settings means none. Here it must be a mistake.
        if password.trim().is_empty() {
            hint = words::PASSWORD_WAS_EMPTY;
            continue;
        }
        if ask(words::TYPE_IT_AGAIN)? == password {
            return Ok(password);
        }
        hint = words::PASSWORDS_NOT_THE_SAME;
    }
    Err(wrong(words::PASSWORDS_NEVER_THE_SAME.into()))
}

fn wrong(hint: String) -> ZonkError {
    ZonkError::from(CommandError::BadCommand { hint })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &[&str]) -> Options {
        Options::read(words).unwrap_or_else(|error| panic!("{words:?}: {error}"))
    }

    #[test]
    fn every_option_in_the_help_can_be_read() {
        for flag in &FLAGS {
            for name in [flag.short, flag.long] {
                let mut words = vec![name];
                if !flag.value.is_empty() {
                    words.push(":8080");
                }
                assert!(Options::read(&words).is_ok(), "{words:?}");
            }
        }
    }

    #[test]
    fn an_address_a_port_or_both_can_be_given() {
        let any = IpAddr::from([0, 0, 0, 0]);
        for (text, address, port) in [
            ("0.0.0.0:8080", Some(any), Some(8080)),
            ("0.0.0.0", Some(any), None),
            (":8080", None, Some(8080)),
            ("[::1]:80", "::1".parse().ok(), Some(80)),
            ("::1", "::1".parse().ok(), None),
        ] {
            let joined = format!("--listen={text}");
            for words in [&["-l", text][..], &["--listen", text], &[&joined]] {
                let options = read(words);
                assert_eq!((options.address, options.port), (address, port), "{text}");
            }
        }
    }

    #[test]
    fn options_come_in_any_order() {
        for words in [
            &["-c", "zonk.toml", "-p"][..],
            &["--password", "--config", "zonk.toml"],
            &["-p", "--config=zonk.toml"],
        ] {
            let options = read(words);
            assert!(options.password);
            assert_eq!(
                options.config.as_deref(),
                Some(std::path::Path::new("zonk.toml"))
            );
        }
        assert_eq!(read(&[]), Options::default());
    }

    #[test]
    fn a_password_typed_in_the_command_is_refused_and_never_repeated() {
        for words in [
            &["-p", "rocket"][..],
            &["--password=rocket"],
            &["--password="],
        ] {
            let error = Options::read(words).unwrap_err();
            assert!(error.message().contains("by itself"), "{words:?}");
            assert!(!format!("{error} {}", error.message()).contains("rocket"));
        }
    }

    /// Answers the questions in order. Gives the questions and the result.
    fn answer(answers: &[&str]) -> (Vec<String>, Result<String, ZonkError>) {
        let mut answers = answers.iter();
        let mut asked = Vec::new();
        let result = ask_password(|question| {
            asked.push(question.to_owned());
            let answer = answers.next().map(|answer| (*answer).to_owned());
            answer.ok_or_else(|| io::Error::other("no terminal"))
        });
        (asked, result)
    }

    #[test]
    fn a_password_has_to_be_typed_the_same_twice() {
        let (asked, password) = answer(&["rocket", "rocket"]);
        assert_eq!(password.as_deref(), Ok("rocket"));
        assert_eq!(asked, ["Pick a password: ", "Type it again: "]);
        let (asked, password) = answer(&["rocket", "rockte", "  ", "comet", "comet"]);
        assert_eq!(password.as_deref(), Ok("comet"));
        assert_eq!(asked[2], "Those weren't the same. Pick a password: ");
        assert_eq!(asked[3], "That was empty. Pick a password: ");
    }

    #[test]
    fn asking_for_a_password_ends() {
        let (asked, password) = answer(&["a", "b", "c", "d", "e", "f", "g", "g"]);
        assert_eq!(asked.len(), 6);
        assert!(
            password
                .unwrap_err()
                .message()
                .contains("the same password")
        );
        // For example when no terminal is there to type in.
        let (_, password) = answer(&["a"]);
        let error = password.unwrap_err();
        assert!(error.message().contains("class_code"));
        // What the system said is for the log only.
        assert!(!error.message().contains("no terminal"));
        assert!(error.to_string().contains("no terminal"));
    }

    #[test]
    fn mistakes_are_said_word_for_word() {
        for (words, says) in [
            (&["-l"][..], "Type something after -l."),
            (
                &["-l", "8080"],
                "8080 isn't an address. Try 0.0.0.0:8080, 0.0.0.0 or :8080.",
            ),
            (&["-x"], "I don't know -x. Try: zonk help"),
            (
                &["zonk.toml"],
                "If zonk.toml is a settings file, type --config zonk.toml.",
            ),
            (
                &["-p", "rocket"],
                "Type --password by itself, and I'll ask you for it.",
            ),
        ] {
            let message = Options::read(words).err().unwrap().message();
            assert_eq!(message, format!("I don't understand that. {says}"));
        }
        let (_, password) = answer(&["a", "b", "c", "d", "e", "f"]);
        assert_eq!(
            password.unwrap_err().message(),
            "I don't understand that. I didn't get the same password twice. Start again."
        );
    }

    #[test]
    fn mistakes_say_what_to_change() {
        for (words, says) in [
            (&["-l"][..], "after -l"),
            (&["-l", "8080"], "8080 isn't an address"),
            (&["-l", "0.0.0.0:99999"], "isn't an address"),
            (&["-l", "zonk-07:80"], "isn't an address"),
            (&["-x"], "I don't know -x"),
            (&["--listen-on=1"], "I don't know --listen-on"),
            (&["--config"], "after --config"),
            (&["zonk.toml"], "type --config zonk.toml"),
        ] {
            let message = Options::read(words).err().unwrap().message();
            assert!(message.contains(says), "{words:?}: {message}");
        }
    }
}
