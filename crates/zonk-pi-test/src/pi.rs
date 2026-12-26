//! Talks to a Pi the way the editor's pages do: plain requests for everything, and the live
//! connection for what a run is doing.

use std::{
    io::ErrorKind,
    net::{TcpStream, ToSocketAddrs},
    process,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::value::RawValue;
use tungstenite::{
    Message, WebSocket,
    client::IntoClientRequest,
    http::{HeaderName, HeaderValue},
};
use ureq::Agent;
use zonk_errors::{CommandError, ZonkError};
use zonk_wire::{
    RunId,
    api::{Done, Hello, HowToRun, Login, NewProject, Page, PageId, Started, Status},
    messages::{FromPage, FromPi, Seen},
};

use crate::{PiTestError, words};

/// The header a page names itself in, as `web/editor/api.js` sends it.
const PAGE_HEADER: &str = "x-zonk-page";
/// How long the Pi gets to answer a request, as the editor gives it.
const PATIENCE: Duration = Duration::from_secs(15);
/// How long the Pi gets to take a connection.
const CONNECT_WITHIN: Duration = Duration::from_secs(5);
/// A page says what it watches at least this often, so the Pi knows it is still there.
const SAY_EVERY: Duration = Duration::from_secs(2);
/// How long one look at the live connection waits for news.
const LOOK: Duration = Duration::from_millis(100);

/// What a request asks the Pi to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Get,
    Post,
    Delete,
}

impl Method {
    const fn name(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Delete => "DELETE",
        }
    }
}

/// Why Zonk said no, as it sends it. Zonk has no type of its own for this.
#[derive(Deserialize)]
struct Refusal {
    code: String,
    message: String,
}

/// A project that was made. The rest of what Zonk says about it isn't needed.
#[derive(Debug, Deserialize)]
struct Made {
    id: String,
}

/// A Pi that answered, and this program's place on it: the name it gives itself as a page, and
/// the cookie that a right class code earned. Neither the class code nor the cookie is ever
/// shown or written down.
pub struct Pi {
    agent: Agent,
    /// The host, with its port if it isn't 80, as it goes in an address.
    authority: String,
    page: PageId,
    cookie: Option<String>,
}

/// The host and port in an address a person typed, such as `zonk.local`, `192.0.2.1:8080` or
/// `http://zonk.local/`.
///
/// # Errors
///
/// [`CommandError::BadCommand`] if it isn't the address of a Pi.
pub fn authority(address: &str) -> Result<String, ZonkError> {
    let wrong = |hint: &str| {
        ZonkError::from(CommandError::BadCommand {
            hint: hint.to_owned(),
        })
    };
    let address = address.trim();
    if address.to_lowercase().starts_with("https://") {
        return Err(wrong(words::ONLY_HTTP));
    }
    let host = address.strip_prefix("http://").unwrap_or(address);
    let host = host.strip_suffix('/').unwrap_or(host);
    let plain = |letter: char| letter.is_ascii_alphanumeric() || ".-:[]_".contains(letter);
    if host.is_empty() || !host.chars().all(plain) {
        return Err(wrong(words::NOT_AN_ADDRESS));
    }
    Ok(host.to_owned())
}

/// The host with a port, for a connection. Without one, it is the web's own port.
fn with_port(authority: &str) -> String {
    let after_host = authority
        .rsplit_once(']')
        .map_or(authority, |(_, rest)| rest);
    if after_host.contains(':') {
        authority.to_owned()
    } else {
        format!("{authority}:80")
    }
}

/// A name for this program as a page, different each time.
fn new_page() -> Result<PageId, ZonkError> {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |since| since.as_millis());
    let number = MADE.fetch_add(1, Ordering::Relaxed);
    let name = format!("pi-test-{}-{now}-{number}", process::id());
    name.parse().map_err(|error: zonk_wire::api::NotAPage| {
        zonk_errors::Internal {
            detail: error.to_string(),
        }
        .into()
    })
}

/// What the Pi sent back.
struct Reply {
    status: u16,
    cookie: Option<String>,
    text: String,
}

impl Pi {
    /// Finds the Pi at `address` and asks who it is.
    ///
    /// # Errors
    ///
    /// [`PiTestError::PiUnreachable`] if nothing answers there, [`PiTestError::OddAnswer`] if
    /// what answers isn't Zonk, and what [`authority`] gives.
    pub fn reach(address: &str) -> Result<(Self, Hello), ZonkError> {
        let config = Agent::config_builder()
            .timeout_global(Some(PATIENCE))
            .timeout_connect(Some(CONNECT_WITHIN))
            .http_status_as_error(false)
            // The Pi is on this network, whatever is set up for the rest of the world.
            .proxy(None)
            .build();
        let pi = Self {
            agent: Agent::new_with_config(config),
            authority: authority(address)?,
            page: new_page()?,
            cookie: None,
        };
        let hello = pi.ask(Method::Get, "/api/hello", None)?;
        Ok((pi, hello))
    }

    /// Sends one request, with what every page sends: where it is from, which page it is, and
    /// the cookie once it has one.
    fn send(&self, method: Method, path: &str, body: Option<&str>) -> Result<Reply, ZonkError> {
        let url = format!("http://{}{path}", self.authority);
        let origin = format!("http://{}", self.authority);
        let cookie = self.cookie.as_deref();
        let sent = match (method, body) {
            (Method::Get, _) => {
                let mut request = self.agent.get(&url).header(PAGE_HEADER, self.page.as_str());
                if let Some(cookie) = cookie {
                    request = request.header("cookie", cookie);
                }
                request.call()
            }
            (Method::Delete, None) => {
                let mut request = self.agent.delete(&url);
                request = request
                    .header(PAGE_HEADER, self.page.as_str())
                    .header("origin", &origin);
                if let Some(cookie) = cookie {
                    request = request.header("cookie", cookie);
                }
                request.call()
            }
            (Method::Post | Method::Delete, body) => {
                let request = if method == Method::Post {
                    self.agent.post(&url)
                } else {
                    self.agent.delete(&url).force_send_body()
                };
                let mut request = request
                    .header(PAGE_HEADER, self.page.as_str())
                    .header("origin", &origin)
                    .header("content-type", "application/json");
                if let Some(cookie) = cookie {
                    request = request.header("cookie", cookie);
                }
                request.send(body.unwrap_or("{}"))
            }
        };
        let unreachable = |error: ureq::Error| PiTestError::PiUnreachable {
            address: self.authority.clone(),
            detail: error.to_string(),
        };
        let mut response = sent.map_err(unreachable)?;
        let cookie = response.headers().get("set-cookie");
        let cookie = cookie.and_then(|cookie| cookie.to_str().ok());
        let cookie = cookie.and_then(|cookie| cookie.split(';').next());
        let cookie = cookie.map(str::to_owned);
        let text = response.body_mut().read_to_string().map_err(unreachable)?;
        Ok(Reply {
            status: response.status().as_u16(),
            cookie,
            text,
        })
    }

    /// Reads a reply as what was asked for, or as Zonk's reason for saying no.
    fn read<T: DeserializeOwned>(asked: &str, reply: &Reply) -> Result<T, ZonkError> {
        let odd = |error: serde_json::Error| PiTestError::OddAnswer {
            asked: asked.to_owned(),
            detail: format!("status {}: {error}", reply.status),
        };
        if (200..300).contains(&reply.status) {
            return Ok(serde_json::from_str(&reply.text).map_err(odd)?);
        }
        let refusal: Refusal = serde_json::from_str(&reply.text).map_err(odd)?;
        Err(PiTestError::Refused {
            asked: asked.to_owned(),
            code: refusal.code,
            message: refusal.message,
        }
        .into())
    }

    fn ask<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&str>,
    ) -> Result<T, ZonkError> {
        let reply = self.send(method, path, body)?;
        Self::read(&format!("{} {path}", method.name()), &reply)
    }

    /// Asks with a body.
    fn ask_with<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T, ZonkError> {
        let body = serde_json::to_string(body).map_err(|error| zonk_errors::Internal {
            detail: error.to_string(),
        })?;
        self.ask(method, path, Some(&body))
    }

    /// Types the class code, and keeps the cookie it earns.
    ///
    /// # Errors
    ///
    /// [`PiTestError::Refused`] with Zonk's own words if the code is wrong, and what any
    /// request can give.
    pub fn log_in(&mut self, code: &str) -> Result<(), ZonkError> {
        let asked = "POST /api/login";
        let login = Login {
            code: code.to_owned(),
        };
        let body = serde_json::to_string(&login).map_err(|error| zonk_errors::Internal {
            detail: error.to_string(),
        })?;
        let reply = self.send(Method::Post, "/api/login", Some(&body))?;
        let Done {} = Self::read(asked, &reply)?;
        let cookie = reply.cookie.ok_or_else(|| PiTestError::OddAnswer {
            asked: asked.to_owned(),
            detail: "it let me in without a cookie".into(),
        })?;
        self.cookie = Some(cookie);
        Ok(())
    }

    /// What the Pi's status page shows: its name and its version of Zonk.
    ///
    /// # Errors
    ///
    /// What any request can give.
    pub fn status(&self) -> Result<Status, ZonkError> {
        self.ask(Method::Get, "/api/status", None)
    }

    /// Makes a project with these blocks. Gives its ID.
    ///
    /// # Errors
    ///
    /// What any request can give.
    pub fn make(&self, name: &str, workspace: &RawValue) -> Result<String, ZonkError> {
        let new = NewProject {
            name: name.to_owned(),
            workspace: Some(workspace),
        };
        let made: Made = self.ask_with(Method::Post, "/api/projects", &new)?;
        let plain = |letter: char| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_';
        if made.id.is_empty() || !made.id.chars().all(plain) {
            return Err(PiTestError::OddAnswer {
                asked: "POST /api/projects".into(),
                detail: format!("a project called {:?}", made.id),
            }
            .into());
        }
        Ok(made.id)
    }

    /// Runs a project, as ZONK! does.
    ///
    /// # Errors
    ///
    /// [`PiTestError::Refused`] with Zonk's own words if it won't run, such as when another
    /// project has a socket it needs, and what any request can give.
    pub fn run(&self, project: &str) -> Result<Started, ZonkError> {
        let path = format!("/api/projects/{project}/run");
        self.ask_with(Method::Post, &path, &HowToRun::default())
    }

    /// Stops a run. One that has ended already has nothing to stop.
    ///
    /// # Errors
    ///
    /// What any request can give.
    pub fn stop(&self, run: RunId) -> Result<(), ZonkError> {
        let Done {} = self.ask(Method::Post, &format!("/api/runs/{run}/stop"), None)?;
        Ok(())
    }

    /// Removes a project for good: into the trash, which also stops it, and then out of it.
    ///
    /// # Errors
    ///
    /// What any request can give.
    pub fn remove(&self, project: &str) -> Result<(), ZonkError> {
        let page = Page {
            page: self.page.clone(),
            take_over: false,
        };
        let Done {} = self.ask_with(Method::Delete, &format!("/api/projects/{project}"), &page)?;
        let Done {} = self.ask(Method::Delete, &format!("/api/trash/{project}"), None)?;
        Ok(())
    }

    /// Opens the live connection and says which project to show.
    ///
    /// # Errors
    ///
    /// [`PiTestError::PiUnreachable`] if the Pi doesn't take the connection, and
    /// [`PiTestError::OddAnswer`] if it doesn't answer as Zonk's live connection does.
    pub fn watch(&self, project: &str) -> Result<LiveView, ZonkError> {
        let unreachable = |detail: String| PiTestError::PiUnreachable {
            address: self.authority.clone(),
            detail,
        };
        let odd = |detail: String| PiTestError::OddAnswer {
            asked: "GET /api/live".into(),
            detail,
        };
        let addresses = with_port(&self.authority).to_socket_addrs();
        let addresses = addresses.map_err(|error| unreachable(error.to_string()))?;
        let mut stream = Err("the name has no address".to_owned());
        for address in addresses {
            stream = TcpStream::connect_timeout(&address, CONNECT_WITHIN)
                .map_err(|error| error.to_string());
            if stream.is_ok() {
                break;
            }
        }
        let stream = stream.map_err(unreachable)?;
        let patient = stream
            .set_read_timeout(Some(PATIENCE))
            .and_then(|()| stream.set_write_timeout(Some(PATIENCE)));
        patient.map_err(|error| unreachable(error.to_string()))?;
        let url = format!("ws://{}/api/live?page={}", self.authority, self.page);
        let mut request = url
            .into_client_request()
            .map_err(|error| odd(error.to_string()))?;
        let origin = format!("http://{}", self.authority);
        let headers = [
            ("origin", Some(origin.as_str())),
            (PAGE_HEADER, Some(self.page.as_str())),
            ("cookie", self.cookie.as_deref()),
        ];
        for (name, value) in headers {
            if let Some(value) = value {
                // Only a cookie could have something a header can't, and then its text isn't
                // repeated.
                let value = HeaderValue::from_str(value)
                    .map_err(|_hidden| odd(format!("{name} can't go in a header")))?;
                request
                    .headers_mut()
                    .insert(HeaderName::from_static(name), value);
            }
        }
        let (socket, _) =
            tungstenite::client(request, stream).map_err(|error| odd(error.to_string()))?;
        let mut live = LiveView {
            socket,
            project: project.to_owned(),
            said: Instant::now(),
            address: self.authority.clone(),
        };
        live.say()?;
        Ok(live)
    }

    /// Waits until a run no longer has its sockets, so the next project can have them. False
    /// if that wasn't seen within `patience`.
    #[must_use]
    pub fn wait_until_ended(&self, project: &str, run: RunId, patience: Duration) -> bool {
        let Ok(mut live) = self.watch(project) else {
            return false;
        };
        let began = Instant::now();
        while began.elapsed() < patience {
            match live.next(LOOK) {
                Ok(Some(seen)) => {
                    let mut running = seen.running.iter();
                    if !running.any(|other| other.run == run && other.phase.active()) {
                        return true;
                    }
                }
                Ok(None) => {}
                Err(_) => return false,
            }
        }
        false
    }
}

/// The live connection, showing one project.
pub struct LiveView {
    socket: WebSocket<TcpStream>,
    project: String,
    said: Instant,
    address: String,
}

impl LiveView {
    fn lost(&self, detail: String) -> ZonkError {
        PiTestError::PiUnreachable {
            address: self.address.clone(),
            detail,
        }
        .into()
    }

    /// Says which project this page has open, which also says the page is still there.
    fn say(&mut self) -> Result<(), ZonkError> {
        let watching = FromPage::Watching {
            project: Some(self.project.clone()),
        };
        let text = serde_json::to_string(&watching).map_err(|error| zonk_errors::Internal {
            detail: error.to_string(),
        })?;
        let sent = self.socket.send(Message::text(text));
        sent.map_err(|error| self.lost(error.to_string()))?;
        self.said = Instant::now();
        Ok(())
    }

    /// What the Pi shows now, if it says so within `wait`. `None` if it says nothing new, or
    /// says something this program doesn't know.
    ///
    /// # Errors
    ///
    /// [`PiTestError::PiUnreachable`] if the connection is gone.
    pub fn next(&mut self, wait: Duration) -> Result<Option<Seen>, ZonkError> {
        if self.said.elapsed() >= SAY_EVERY {
            self.say()?;
        }
        let wait = wait.max(Duration::from_millis(1));
        let waiting = self.socket.get_ref().set_read_timeout(Some(wait));
        waiting.map_err(|error| self.lost(error.to_string()))?;
        match self.socket.read() {
            Ok(Message::Text(text)) => Ok(serde_json::from_str::<FromPi>(text.as_str())
                .ok()
                .map(|FromPi::Seen(seen)| seen)),
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                Ok(None)
            }
            Err(error) => Err(self.lost(error.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_a_host_with_or_without_a_port() {
        for (typed, wanted) in [
            ("zonk.local", "zonk.local"),
            (" zonk-07.local ", "zonk-07.local"),
            ("192.0.2.1:8080", "192.0.2.1:8080"),
            ("http://zonk.local/", "zonk.local"),
            ("http://192.0.2.1:8080", "192.0.2.1:8080"),
            ("[2001:db8::1]:8080", "[2001:db8::1]:8080"),
        ] {
            assert_eq!(authority(typed).unwrap(), wanted);
        }
        for typed in [
            "",
            "http://",
            "zonk.local/editor",
            "two words",
            "me@zonk.local",
            "zonk.local?x",
        ] {
            let error = authority(typed).unwrap_err();
            assert_eq!(
                error.message(),
                "I don't understand that. Give the Pi's address like zonk.local or 192.0.2.1:8080.",
                "{typed}"
            );
        }
        let error = authority("https://zonk.local").unwrap_err();
        assert_eq!(
            error.message(),
            "I don't understand that. I can only use http, which is what a Pi on your own network speaks."
        );
    }

    #[test]
    fn a_connection_goes_to_port_80_unless_the_address_says_another() {
        for (authority, wanted) in [
            ("zonk.local", "zonk.local:80"),
            ("zonk.local:8080", "zonk.local:8080"),
            ("192.0.2.1", "192.0.2.1:80"),
            ("[2001:db8::1]", "[2001:db8::1]:80"),
            ("[2001:db8::1]:8080", "[2001:db8::1]:8080"),
        ] {
            assert_eq!(with_port(authority), wanted);
        }
    }

    #[test]
    fn each_page_name_is_a_new_one() {
        let (one, two) = (new_page().unwrap(), new_page().unwrap());
        assert_ne!(one, two);
        assert!(one.as_str().starts_with("pi-test-"));
    }

    #[test]
    fn a_reply_is_read_as_what_was_asked_for_or_as_why_not() {
        let reply = |status, text: &str| Reply {
            status,
            cookie: None,
            text: text.to_owned(),
        };
        let made: Made = Pi::read("POST /api/projects", &reply(200, r#"{"id":"a1"}"#)).unwrap();
        assert_eq!(made.id, "a1");
        let refused = reply(
            409,
            r#"{"code":"socket_leased","message":"Alarm is using D16."}"#,
        );
        let error = Pi::read::<Made>("POST /api/projects/a1/run", &refused).unwrap_err();
        assert_eq!(error.code(), "pi_refused");
        assert_eq!(error.message(), "Alarm is using D16.");
        // Something else's web server.
        for odd in [
            reply(200, "<html>"),
            reply(404, "Not found"),
            reply(200, "{}"),
        ] {
            let error = Pi::read::<Made>("GET /api/hello", &odd).unwrap_err();
            assert_eq!(error.code(), "pi_odd_answer", "{}", odd.text);
        }
    }
}
