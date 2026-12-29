//! The class code: who may use this Pi's editor.

use std::{
    collections::BTreeMap,
    fmt, fs,
    io::{self, ErrorKind},
    net::IpAddr,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zonk_errors::ZonkError;
use zonk_store::StoreError;
use zonk_util::{
    files::{Readers, write_whole},
    sync::lock,
};

use crate::WebError;

const COOKIE: &str = "zonk";
/// This many wrong guesses in a row are free. After that each one takes longer.
const FREE_GUESSES: u32 = 5;
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// More addresses than a classroom has, but not enough to fill the memory.
const MOST_GUESSERS: usize = 1_000;

/// Who may use the editor, out of everyone who can reach it.
///
/// Two can't be compared, because that would compare their codes letter by letter:
///
/// ```compile_fail
/// use zonk_web::Access;
/// let same = Access::Code("rocket".into()) == Access::Code("rocket".into());
/// ```
#[derive(Debug, Clone)]
pub enum Access {
    /// Everyone. There is no class code.
    Open,
    /// Only people who type this class code.
    Code(Code),
    /// Nobody, because the settings that say it can't be read.
    Locked,
}

impl Access {
    /// Whether nobody may use the editor, because its settings couldn't be read.
    #[must_use]
    pub const fn is_locked(&self) -> bool {
        matches!(self, Self::Locked)
    }

    /// Whether this asks for the code `text`, tidied the same way. Only for tests, which have no
    /// other way to look inside a code.
    #[cfg(any(test, feature = "test-fixtures"))]
    #[must_use]
    pub fn is_code(&self, text: &str) -> bool {
        matches!(self, Self::Code(code) if code.0 == tidy(text))
    }
}

/// A class code, without its capitals and spaces. It can't be printed or compared, so a log line
/// can't show it and a check can't give away how much of a guess was right. The only thing done
/// with one is signing it, to check a login or a cookie.
///
/// ```compile_fail
/// use zonk_web::Code;
/// let same = Code::new("rocket") == Code::new("rocket");
/// ```
#[derive(Clone)]
pub struct Code(String);

impl Code {
    /// The code in `text`. Capitals and spaces don't matter, because codes are read from a board
    /// and typed by hand.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self(tidy(text))
    }

    /// An empty code counts as none.
    const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<&str> for Code {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl fmt::Debug for Code {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Code(hidden)")
    }
}

/// Checks class codes and the cookies that a right one earns.
pub struct ClassCode {
    access: Access,
    secret: [u8; 64],
    guesses: Mutex<BTreeMap<IpAddr, Guesses>>,
}

#[derive(Debug, Clone, Copy)]
struct Guesses {
    wrong: u32,
    wait_until: Instant,
}

impl fmt::Debug for ClassCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ClassCode(hidden)")
    }
}

impl ClassCode {
    /// An empty code counts as none.
    #[must_use]
    pub fn new(access: Access, secret: [u8; 64]) -> Self {
        let access = match access {
            Access::Code(code) if code.is_empty() => Access::Open,
            other => other,
        };
        Self {
            access,
            secret,
            guesses: Mutex::default(),
        }
    }

    pub(crate) const fn access(&self) -> &Access {
        &self.access
    }

    /// The cookie for someone who typed the right code.
    pub(crate) fn log_in(&self, from: IpAddr, guess: &str) -> Result<String, WebError> {
        let code = match &self.access {
            Access::Code(code) => code,
            Access::Locked => return Err(WebError::ClassCodeUnknown),
            // Only a page from before the code was taken away asks. Refreshing it helps.
            Access::Open => {
                return Err(WebError::BadRequest {
                    detail: "there is no class code".into(),
                });
            }
        };
        let now = Instant::now();
        let mut guesses = lock(&self.guesses);
        let before = guesses.get(&from).copied();
        if let Some(wait) = before
            .map(|before| before.wait_until.saturating_duration_since(now))
            .filter(|wait| !wait.is_zero())
        {
            let seconds = wait.as_secs().saturating_add(1);
            return Err(WebError::TooManyGuesses { seconds });
        }
        // Comparing the two signatures takes the same time however much of the guess is right.
        if self
            .sign(&Code::new(guess))
            .verify_slice(&self.sign(code).finalize().into_bytes())
            .is_ok()
        {
            guesses.remove(&from);
            let token = hex(&self.sign(code).finalize().into_bytes());
            return Ok(format!(
                "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000"
            ));
        }
        let wrong = before.map_or(0, |before| before.wrong).saturating_add(1);
        let extra = wrong.saturating_sub(FREE_GUESSES).min(6);
        let wait = if extra == 0 {
            Duration::ZERO
        } else {
            Duration::from_secs(2_u64.saturating_pow(extra)).min(LONGEST_WAIT)
        };
        if guesses.len() >= MOST_GUESSERS {
            guesses.retain(|_, guesses| guesses.wait_until > now);
        }
        let wait_until = now.checked_add(wait).unwrap_or(now);
        guesses.insert(from, Guesses { wrong, wait_until });
        Err(WebError::WrongCode)
    }

    /// Whether someone with this `Cookie` header may come in. Changing the code ends old cookies.
    pub(crate) fn allows(&self, cookies: &str) -> bool {
        let code = match &self.access {
            Access::Open => return true,
            Access::Locked => return false,
            Access::Code(code) => code,
        };
        let mut pairs = cookies
            .split(';')
            .filter_map(|pair| pair.trim().split_once('='));
        let token = pairs
            .find(|(name, _)| *name == COOKIE)
            .map(|(_, token)| token);
        let token = token.and_then(from_hex);
        token.is_some_and(|token| self.sign(code).verify_slice(&token).is_ok())
    }

    fn sign(&self, code: &Code) -> Hmac<Sha256> {
        // The key is exactly as long as the signer works with, so it is used as it is.
        let mut signer = Hmac::<Sha256>::new(&self.secret.into());
        signer.update(code.0.as_bytes());
        signer
    }
}

/// Takes out capitals and spaces.
fn tidy(code: &str) -> String {
    let letters = code.chars().filter(|letter| !letter.is_whitespace());
    letters.flat_map(char::to_lowercase).collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u8>> = text
        .chars()
        .map(|letter| {
            letter
                .to_digit(16)
                .and_then(|digit| u8::try_from(digit).ok())
        })
        .collect();
    let digits = digits.filter(|digits| digits.len() == 64)?;
    let (pairs, _) = digits.as_chunks::<2>();
    let bytes = pairs.iter().map(|[high, low]| high << 4 | low);
    Some(bytes.collect())
}

/// This Pi's own secret, made the first time. With it, logging in lasts through a restart.
///
/// # Errors
///
/// `StorageFailed` if the secret is there but can't be read, or a new one can't be kept. One
/// that can't be read is left as it is, because a new one would log everyone out. `NoRandom` if
/// the system gives no random numbers to make a new one.
pub fn read_secret(folder: &Path) -> Result<[u8; 64], ZonkError> {
    let file = folder.join("secret");
    let failed = |error| StoreError::failed(file.display(), error);
    if let Some(secret) = kept_secret(fs::read(&file)).map_err(failed)? {
        return Ok(secret);
    }
    let mut secret = [0; 64];
    getrandom::fill(&mut secret)
        .map_err(|error| StoreError::no_random("the login secret", error))?;
    write_whole(&file, &secret, Readers::Owner).map_err(failed)?;
    Ok(secret)
}

/// The kept secret, if there is one to use. A missing one is made. So is one of the wrong size,
/// which is of no use. Any other failure is returned, so the secret isn't replaced.
fn kept_secret(read: io::Result<Vec<u8>>) -> io::Result<Option<[u8; 64]>> {
    match read {
        Ok(found) => {
            let size = found.len();
            let secret = <[u8; 64]>::try_from(found).ok();
            if secret.is_none() {
                tracing::warn!(
                    size,
                    "the login secret is the wrong size, so a new one is made"
                );
            }
            Ok(secret)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
    const THERE: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

    fn code(code: &str) -> ClassCode {
        ClassCode::new(Access::Code(code.into()), [7; 64])
    }

    fn cookie(set: &str) -> &str {
        set.split(';').next().unwrap()
    }

    #[test]
    fn the_right_code_earns_a_cookie_that_works_after_a_restart() {
        let set = code("Blue Rocket").log_in(HERE, " blue  ROCKET").unwrap();
        assert!(set.contains("HttpOnly") && set.contains("SameSite=Strict"));
        assert!(!set.to_lowercase().contains("rocket"));
        let cookies = format!("other=1; {}", cookie(&set));
        assert!(code("blue rocket").allows(&cookies));
        assert!(!code("red rocket").allows(&cookies));
        let other_pi = ClassCode::new(Access::Code("blue rocket".into()), [8; 64]);
        assert!(!other_pi.allows(&cookies));
    }

    #[test]
    fn broken_cookies_are_refused() {
        let class = code("rocket");
        for bad in [
            "",
            "zonk",
            "zonk=",
            "zonk=12",
            "zonk=zz",
            &format!("zonk={}", "é".repeat(64)),
        ] {
            assert!(!class.allows(bad), "{bad}");
        }
        assert!(!class.allows(&format!("zonk={}", "0".repeat(64))));
    }

    #[test]
    fn guessing_gets_slower_for_the_guesser_only() {
        let class = code("rocket");
        for _ in 0..=FREE_GUESSES {
            assert_eq!(class.log_in(HERE, "banana"), Err(WebError::WrongCode));
        }
        let slowed = class.log_in(HERE, "rocket");
        assert!(matches!(
            slowed,
            Err(WebError::TooManyGuesses { seconds: 1..=3 })
        ));
        assert!(class.log_in(THERE, "rocket").is_ok());
    }

    #[test]
    fn a_right_code_forgives_earlier_guesses() {
        let class = code("rocket");
        for _ in 0..3 {
            for _ in 0..FREE_GUESSES {
                assert_eq!(class.log_in(HERE, "x"), Err(WebError::WrongCode));
            }
            assert!(class.log_in(HERE, "rocket").is_ok());
        }
    }

    #[test]
    fn a_flood_of_addresses_is_forgotten_again() {
        let class = code("rocket");
        for number in 0..3_000_u32 {
            let from = IpAddr::V4(Ipv4Addr::from_bits(number));
            assert_eq!(class.log_in(from, "x"), Err(WebError::WrongCode));
        }
        assert!(class.guesses.lock().unwrap().len() <= MOST_GUESSERS);
    }

    #[test]
    fn without_a_code_everyone_gets_in() {
        for class in [ClassCode::new(Access::Open, [7; 64]), code("  ")] {
            assert!(class.allows("") && class.allows("zonk=12"));
            let asked = class.log_in(HERE, "rocket");
            assert!(matches!(asked, Err(WebError::BadRequest { .. })));
        }
    }

    #[test]
    fn nobody_gets_in_when_the_settings_cannot_be_read() {
        let class = ClassCode::new(Access::Locked, [7; 64]);
        assert_eq!(class.log_in(HERE, ""), Err(WebError::ClassCodeUnknown));
        assert!(!class.allows("") && !class.allows("zonk="));
        let right = code("rocket").log_in(HERE, "rocket").unwrap();
        assert!(!class.allows(cookie(&right)));
        assert_eq!(format!("{:?}", code("rocket")), "ClassCode(hidden)");
    }

    #[test]
    fn a_code_is_never_printed() {
        let code = Code::new("Blue Rocket");
        let access = Access::Code(code.clone());
        let printed = format!("{code:?} {code:#?} {access:?} {access:#?}");
        let printed = printed.to_lowercase();
        assert!(
            !printed.contains("blue") && !printed.contains("rocket"),
            "{printed}"
        );
        assert_eq!(format!("{code:?}"), "Code(hidden)");
        assert_eq!(format!("{access:?}"), "Code(Code(hidden))");
    }

    #[test]
    fn a_code_drops_capitals_and_spaces() {
        let access = Access::Code(" Blue\tROCKET ".into());
        assert!(access.is_code("bluerocket") && access.is_code("blue rocket"));
        assert!(!access.is_code("red rocket"));
        assert!(!Access::Open.is_code("") && !Access::Locked.is_code(""));
        assert!(Access::Locked.is_locked());
        assert!(!Access::Open.is_locked() && !access.is_locked());
    }

    #[test]
    fn the_secret_is_made_once_and_only_zonk_can_read_it() {
        let folder = tempfile::tempdir().unwrap();
        let secret = read_secret(folder.path()).unwrap();
        assert_eq!(read_secret(folder.path()), Ok(secret));
        #[cfg(unix)]
        {
            let about = fs::metadata(folder.path().join("secret")).unwrap();
            assert_eq!(about.permissions().mode() & 0o777, 0o600);
        }
        assert_ne!(secret, [0; 64]);
        assert!(read_secret(&folder.path().join("none")).is_err());
    }

    #[test]
    fn only_a_missing_or_useless_secret_is_made_again() {
        assert_eq!(kept_secret(Ok(vec![1; 64])).unwrap(), Some([1; 64]));
        assert_eq!(kept_secret(Ok(vec![1; 10])).unwrap(), None);
        assert_eq!(kept_secret(Err(ErrorKind::NotFound.into())).unwrap(), None);
        for kind in [ErrorKind::PermissionDenied, ErrorKind::Other] {
            assert!(kept_secret(Err(kind.into())).is_err(), "{kind}");
        }
    }

    #[test]
    fn a_secret_that_cant_be_read_stays_as_it_is() {
        let folder = tempfile::tempdir().unwrap();
        // A folder can't be read as a secret.
        let file = folder.path().join("secret");
        fs::create_dir(&file).unwrap();
        let result = read_secret(folder.path());
        assert!(
            matches!(
                result.as_ref().map_err(ZonkError::downcast_ref),
                Err(Some(StoreError::StorageFailed { .. }))
            ),
            "{result:?}"
        );
        assert!(file.is_dir());
    }

    #[test]
    fn a_secret_of_the_wrong_size_is_made_again_for_zonk_only() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("secret");
        fs::write(&file, "short").unwrap();
        #[cfg(unix)]
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        let secret = read_secret(folder.path()).unwrap();
        assert_eq!(fs::read(&file).unwrap(), secret);
        #[cfg(unix)]
        {
            let about = fs::metadata(&file).unwrap();
            assert_eq!(about.permissions().mode() & 0o777, 0o600);
        }
    }
}
