//! Drives a real Firefox through geckodriver, with a real server and an in-memory board.

use std::{
    env, fs,
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, mpsc::channel},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde_json::{Value as Json, json};
use tokio::sync::oneshot;
use tracing_subscriber::{filter::Targets, prelude::*};
use zonk_board::MemoryBoard;
use zonk_store::{ProjectId, Store};
use zonk_web::{Access, PathwayFiles, Site, serve, testing::app_with_pathways};

const PATIENCE: Duration = Duration::from_secs(20);

/// Prints what each run is asked and does, with when, so a test that fails shows the server's
/// side too. The test's output is shown only when it fails.
fn note_what_runs_do() {
    let only_runs = Targets::new().with_target("zonk_runner", tracing::Level::DEBUG);
    let print = tracing_subscriber::fmt::layer()
        .with_test_writer()
        .with_ansi(false);
    // Only the first browser of a test sets it; the others find it set.
    drop(
        tracing_subscriber::registry()
            .with(print)
            .with(only_runs)
            .try_init(),
    );
}

/// A server, and a browser that has its page open.
pub struct Browser {
    pub board: MemoryBoard,
    pub store: Arc<Store>,
    server: Server,
    access: Access,
    /// The teachers' pathways Zonk reads when it starts.
    pathways: Vec<PathwayFiles>,
    driver: Child,
    session: String,
    pub folder: tempfile::TempDir,
}

impl Browser {
    /// Opens the editor and types the class code.
    pub fn logged_in() -> Self {
        Self::logged_in_with(false)
    }

    /// The same, for someone who uses dark mode.
    pub fn logged_in_with(dark: bool) -> Self {
        Self::logged_in_as(Self::open(Access::Code("rocket".into()), dark))
    }

    /// The same, for someone whose computer is set to reduce motion.
    pub fn logged_in_calm() -> Self {
        Self::logged_in_as(Self::open_with(Access::Code("rocket".into()), false, true))
    }

    /// Opens the editor on a Pi with these pathways, and types the class code.
    pub fn logged_in_with_pathways(pathways: Vec<PathwayFiles>, dark: bool) -> Self {
        let mut browser = Self::open(Access::Code("rocket".into()), dark);
        browser.pathways = pathways;
        browser.restart_zonk();
        browser.go("/");
        Self::logged_in_as(browser)
    }

    /// Gives Zonk these pathways the next time it starts.
    pub fn set_pathways(&mut self, pathways: Vec<PathwayFiles>) {
        self.pathways = pathways;
    }

    fn logged_in_as(browser: Self) -> Self {
        browser.wait_for("return !!document.querySelector('#code')");
        browser.type_in("#code", "rocket\u{e007}");
        browser.wait_for("return document.querySelector('#projects')?.disabled === false");
        browser
    }

    pub fn open(access: Access, dark: bool) -> Self {
        Self::open_with(access, dark, false)
    }

    fn open_with(access: Access, dark: bool, calm: bool) -> Self {
        note_what_runs_do();
        let folder = tempfile::tempdir().unwrap();
        let board = MemoryBoard::new();
        let store = Arc::new(Store::open(folder.path()).unwrap());
        let server = Server::start(&board, &store, folder.path(), access.clone(), 0, Vec::new());
        let port = free_port();
        let program = env::var("GECKODRIVER").unwrap_or_else(|_| "geckodriver".into());
        let driver = Command::new(program)
            .args(["--port", &port.to_string()])
            .stdout(console())
            .stderr(Stdio::null())
            .spawn()
            .expect("geckodriver is needed for these tests");
        let mut browser = Self {
            board,
            store,
            server,
            access,
            pathways: Vec::new(),
            driver,
            session: format!("http://127.0.0.1:{port}/session"),
            folder,
        };
        let wanted = json!({ "capabilities": { "alwaysMatch": {
            "moz:firefoxOptions": { "args": ["-headless", "--width=1280", "--height=800"],
                "prefs": {
                    "devtools.console.stdout.content": true,
                    "layout.css.prefers-color-scheme.content-override": i32::from(!dark),
                    "ui.prefersReducedMotion": i32::from(calm),
                } },
            "timeouts": { "script": 20_000, "pageLoad": 20_000 },
        } } });
        let began = Instant::now();
        let made = loop {
            match browser.try_post("", &wanted) {
                Ok(made) => break made,
                Err(error) if began.elapsed() > PATIENCE => panic!("no browser: {error}"),
                Err(_not_ready) => thread::sleep(Duration::from_millis(100)),
            }
        };
        let id = made["value"]["sessionId"].as_str().unwrap().to_owned();
        browser.session = format!("{}/{id}", browser.session);
        browser.go("/");
        browser
    }

    fn try_post(&self, path: &str, body: &Json) -> Result<Json, String> {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build();
        let reply = ureq::Agent::new_with_config(agent)
            .post(format!("{}{path}", self.session))
            .send_json(body)
            .map_err(|error| error.to_string())?;
        let ok = reply.status().is_success();
        let body: Json = reply
            .into_body()
            .read_json()
            .map_err(|error| error.to_string())?;
        if ok { Ok(body) } else { Err(body.to_string()) }
    }

    fn post(&self, path: &str, body: &Json) -> Json {
        self.try_post(path, body)
            .unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    pub fn go(&self, path: &str) {
        let url = format!("http://{}{path}", self.server.address);
        self.post("/url", &json!({ "url": url }));
    }

    /// Runs a script in the page. `return` gives its answer, and it may wait for promises.
    pub fn run(&self, script: &str) -> Json {
        let script = format!(
            "const done = arguments[arguments.length - 1];
             (async () => {{ {script} }})().then(
                (value) => done({{ value: value ?? null }}),
                (error) => done({{ error: String(error) + error.stack }}));"
        );
        let answer = self.post("/execute/async", &json!({ "script": script, "args": [] }));
        let answer = &answer["value"];
        assert!(answer["error"].is_null(), "{}", answer["error"]);
        answer["value"].clone()
    }

    /// Runs a script again and again until it gives an element, and gives its WebDriver name. The
    /// element may be drawn again before WebDriver has it, which is stale; then it looks again.
    fn find_by_script(&self, what: &str, script: &str) -> String {
        let began = Instant::now();
        loop {
            match self.try_post("/execute/sync", &json!({ "script": script, "args": [] })) {
                Ok(found) => {
                    let element = found["value"]
                        .as_object()
                        .and_then(|found| found.values().next());
                    if let Some(element) = element.and_then(Json::as_str) {
                        return element.to_owned();
                    }
                }
                Err(error) if error.contains("stale element") => {}
                Err(error) => panic!("finding {what}: {error}"),
            }
            if began.elapsed() > PATIENCE {
                self.take_picture("failed");
                let text = self.run("return document.body.innerText");
                panic!("never found {what}\nThe page says: {text}");
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// Undoes the last change to the blocks, or with `redo` does it again. Blockly puts a change
    /// on its undo list only after the next frame is drawn, so this waits for that first, as no
    /// person is quicker.
    pub fn undo(&self, redo: bool) {
        self.run(&format!(
            "await new Promise((done) => requestAnimationFrame(() => setTimeout(done, 0)));
             Blockly.getMainWorkspace().undo({redo});"
        ));
    }

    /// Runs a script again and again until its answer is true, or anything else that counts.
    pub fn wait_for(&self, script: &str) -> Json {
        let began = Instant::now();
        loop {
            let answer = self.run(script);
            if !matches!(answer, Json::Null | Json::Bool(false)) {
                return answer;
            }
            if began.elapsed() > PATIENCE {
                self.take_picture("failed");
                let text = self.run("return document.body.innerText");
                panic!("never happened: {script}\nThe page says: {text}");
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn element(&self, selector: &str) -> String {
        self.wait_for(&format!(
            "return !!document.querySelector({})",
            json!(selector)
        ));
        let found = self.post(
            "/element",
            &json!({ "using": "css selector", "value": selector }),
        );
        let found = found["value"].as_object().unwrap().values().next().unwrap();
        found.as_str().unwrap().to_owned()
    }

    pub fn click(&self, selector: &str) {
        self.act_on(selector, "click", &json!({}), |_| {});
    }

    /// Finds an element and acts on it, such as `click`. The page may draw the element again in
    /// between, as the live view does ten times a second, which leaves the one found stale. Then
    /// it is found again. `between` runs after each finding, so a test can draw it again.
    fn act_on(&self, selector: &str, action: &str, body: &Json, mut between: impl FnMut(&Self)) {
        self.act(selector, action, body, |browser| {
            let element = browser.element(selector);
            between(browser);
            element
        });
    }

    /// Acts on the element `find` gives, and finds it again each time it was stale. WebDriver
    /// says an element is stale before it acts, so a second try never acts twice. `what` names
    /// the element if it fails.
    fn act(&self, what: &str, action: &str, body: &Json, mut find: impl FnMut(&Self) -> String) {
        let began = Instant::now();
        loop {
            let element = find(self);
            match self.try_post(&format!("/element/{element}/{action}"), body) {
                Ok(_) => return,
                Err(error) if error.contains("stale element") && began.elapsed() < PATIENCE => {
                    eprintln!("{action} on {what} again, after: {error}");
                }
                Err(error) => panic!("{action} on {what}: {error}"),
            }
        }
    }

    /// Clicks the newest button with these words on it. A menu item's words leave out its
    /// shortcut key. A button drawn again before the click, such as each breakpoint's Remove
    /// button as the live view comes in, is found again by its words.
    pub fn press(&self, words: &str) {
        // Finding the button and naming it to WebDriver is one step, so it can't be drawn again
        // in between. It can still be drawn again before the click, which then finds it again.
        let find = format!(
            "const words = (button) =>
                 (button.querySelector('.blocklyShortcutContainer > span:first-child') ?? button)
                     .textContent.trim();
             return [...document.querySelectorAll('button, .blocklyMenuItem')]
                .filter((button) => words(button) === {} && !button.disabled && button.checkVisibility())
                .at(-1) ?? null;",
            json!(words)
        );
        let what = format!("the {words} button");
        self.act(&what, "click", &json!({}), |browser| {
            browser.find_by_script(&what, &find)
        });
    }

    pub fn type_in(&self, selector: &str, text: &str) {
        self.act_on(selector, "value", &json!({ "text": text }), |_| {});
    }

    /// Presses keys where the page's focus is. `\u{e009}` is Ctrl, held until the end.
    pub fn keys(&self, keys: &str) {
        let down = keys
            .chars()
            .map(|key| json!({ "type": "keyDown", "value": key.to_string() }));
        let up = keys
            .chars()
            .rev()
            .map(|key| json!({ "type": "keyUp", "value": key.to_string() }));
        let actions: Vec<Json> = down.chain(up).collect();
        let actions = json!({ "actions": [{ "type": "key", "id": "keys", "actions": actions }] });
        self.post("/actions", &actions);
    }

    /// Makes the browser's window this size.
    pub fn window(&self, width: u32, height: u32) {
        self.post("/window/rect", &json!({ "width": width, "height": height }));
    }

    /// Presses the mouse at one place in the window, and lets go at another.
    pub fn drag(&self, from: (i64, i64), to: (i64, i64)) {
        let at = |(x, y): (i64, i64), wait: u32| json!({ "type": "pointerMove", "x": x, "y": y, "duration": wait });
        let middle = ((from.0 + to.0) / 2, (from.1 + to.1) / 2);
        let steps = json!([
            at(from, 0),
            { "type": "pointerDown", "button": 0 },
            at(middle, 100),
            at(to, 100),
            { "type": "pointerUp", "button": 0 },
        ]);
        let mouse = json!({ "type": "pointer", "id": "mouse", "actions": steps });
        self.post("/actions", &json!({ "actions": [mouse] }));
    }

    /// Turns the mouse wheel at a place in the window, holding a key such as `CTRL` or `SHIFT`,
    /// or none. A positive `down` turns it toward the person, as scrolling down a page does.
    pub fn wheel(&self, (x, y): (i64, i64), down: i64, holding: Option<char>) {
        let hold = |kind: &str| match holding {
            Some(key) => json!({ "type": kind, "value": key.to_string() }),
            None => json!({ "type": "pause", "duration": 0 }),
        };
        let keys = json!({ "type": "key", "id": "keys", "actions": [
            hold("keyDown"),
            { "type": "pause", "duration": 0 },
            hold("keyUp"),
        ] });
        let wheel = json!({ "type": "wheel", "id": "wheel", "actions": [
            { "type": "pause", "duration": 0 },
            { "type": "scroll", "x": x, "y": y, "deltaX": 0, "deltaY": down, "duration": 0 },
            { "type": "pause", "duration": 0 },
        ] });
        self.post("/actions", &json!({ "actions": [keys, wheel] }));
    }

    /// Clicks the left mouse button at a place in the window.
    pub fn click_at(&self, (x, y): (i64, i64)) {
        self.drag((x, y), (x, y));
    }

    /// Clicks the right mouse button at a place in the window.
    pub fn right_click_at(&self, (x, y): (i64, i64)) {
        let steps = json!([
            { "type": "pointerMove", "x": x, "y": y, "duration": 0 },
            { "type": "pointerDown", "button": 2 },
            { "type": "pointerUp", "button": 2 },
        ]);
        let mouse = json!({ "type": "pointer", "id": "mouse", "actions": steps });
        self.post("/actions", &json!({ "actions": [mouse] }));
    }

    /// Where a block is in the window: a spot on its own shape, left of its words.
    pub fn spot(&self, block: &str) -> (i64, i64) {
        let spot = self.run(&format!(
            "const block = Blockly.getMainWorkspace().getBlockById({});
             const box = block.pathObject.svgPath.getBoundingClientRect();
             return [Math.round(box.left + 5), Math.round(box.bottom - 25)];",
            json!(block)
        ));
        (spot[0].as_i64().unwrap(), spot[1].as_i64().unwrap())
    }

    /// Clicks a block, which selects it.
    pub fn choose(&self, block: &str) {
        let spot = self.spot(block);
        self.drag(spot, spot);
        self.wait_for(&format!(
            "return Blockly.common.getSelected()?.id === {}",
            json!(block)
        ));
    }

    /// Opens a drawer, and waits for its blocks.
    pub fn open_drawer(&self, name: &str) {
        self.run(&format!(
            "document.querySelector('[data-drawer]')?.removeAttribute('data-drawer');
             [...document.querySelectorAll('.blocklyToolboxCategory')]
                .find((drawer) => drawer.textContent.trim() === {})
                .setAttribute('data-drawer', '');",
            json!(name)
        ));
        self.click("[data-drawer]");
        self.wait_for("return Blockly.getMainWorkspace().getFlyout().isVisible()");
    }

    /// Drags the first block of a kind out of the open drawer.
    pub fn drag_out(&self, kind: &str, to: (i64, i64)) {
        let from = self.run(&format!(
            "const block = Blockly.getMainWorkspace().getFlyout().getWorkspace()
                .getTopBlocks().find((block) => block.type === {});
             const box = block.pathObject.svgPath.getBoundingClientRect();
             return [Math.round(box.left + 5), Math.round(box.bottom - 25)];",
            json!(kind)
        ));
        self.drag((from[0].as_i64().unwrap(), from[1].as_i64().unwrap()), to);
    }

    /// Opens another page in the same browser, and uses it from now on. Gives the old one's name.
    pub fn another_page(&self) -> String {
        let old = ureq::get(format!("{}/window", self.session))
            .call()
            .unwrap()
            .into_body()
            .read_json::<Json>()
            .unwrap();
        let new = self.post("/window/new", &json!({ "type": "window" }));
        self.use_page(new["value"]["handle"].as_str().unwrap());
        old["value"].as_str().unwrap().to_owned()
    }

    /// The names of the pages open in this browser.
    pub fn pages(&self) -> Vec<String> {
        let pages = ureq::get(format!("{}/window/handles", self.session))
            .call()
            .unwrap()
            .into_body()
            .read_json::<Json>()
            .unwrap();
        let names = pages["value"].as_array().unwrap().iter();
        names
            .map(|name| name.as_str().unwrap().to_owned())
            .collect()
    }

    pub fn use_page(&self, name: &str) {
        self.post("/window", &json!({ "handle": name }));
    }

    /// Ends Zonk and starts it again, as if the Pi had been turned off and on.
    pub fn restart_zonk(&mut self) {
        self.stop_zonk();
        self.start_zonk();
    }

    /// Stops the Zonk server, as if the Pi were turned off. `start_zonk` starts it again.
    pub fn stop_zonk(&mut self) {
        self.server.stop();
    }

    pub fn start_zonk(&mut self) {
        let port = self.server.address.port();
        let (folder, access) = (self.folder.path(), self.access.clone());
        let pathways = self.pathways.clone();
        self.server = Server::start(&self.board, &self.store, folder, access, port, pathways);
    }

    /// Makes Zonk tell pages that connect from now on that its live messages have this version.
    pub fn set_live_version(&self, version: u32) {
        zonk_web::testing::set_live_version(&self.server.app, version);
    }

    /// Makes the page think that the Pi can't be reached, until it is loaded again.
    pub fn cut_off(&self) {
        self.run("window.fetch = () => Promise.reject(new Error('cut off'));");
    }

    /// Opens `path` in another page, and uses it from now on. From before it loads, its requests
    /// to addresses that start with `api` act as if the Pi couldn't be reached, until
    /// `reach_again`. The page that opens it has to be one of Zonk's.
    pub fn open_cut_off(&self, path: &str, api: &str) {
        let before = self.pages();
        // A page opened this way keeps what is set on it before it loads, because its window
        // is used again for the first page it loads from the same place.
        self.run(&format!(
            "const opened = window.open({path}, '_blank');
             const real = opened.fetch.bind(opened);
             opened.cutOff = true;
             opened.fetch = (asked, ...rest) => opened.cutOff && String(asked).startsWith({api})
                 ? Promise.reject(new TypeError('cut off'))
                 : real(asked, ...rest);",
            path = json!(path),
            api = json!(api),
        ));
        self.until("the page opens", || self.pages().len() > before.len());
        let opened = self.pages().into_iter().find(|page| !before.contains(page));
        self.use_page(&opened.unwrap());
    }

    /// Lets a page opened with `open_cut_off` reach the Pi again.
    pub fn reach_again(&self) {
        self.run("window.cutOff = false;");
    }

    /// Makes the page lose its live connection to the Pi, while Zonk goes on running, as if the
    /// network broke. It can't connect again until `reach_the_pi_again`.
    pub fn lose_the_pi(&self) {
        self.run(
            "const Real = window.zonkRealSocket ??= WebSocket;
             const send = Real.prototype.send;
             // The page's own connection is found by the next thing it sends, at most 3 seconds on.
             const socket = await new Promise((found) => {
                 Real.prototype.send = function (text) {
                     found(this);
                     return send.call(this, text);
                 };
             });
             Real.prototype.send = send;
             // A connection to an address that isn't the live one fails at once.
             window.WebSocket = class extends Real {
                 constructor() { super(`ws://${location.host}/api/not-live`); }
             };
             socket.close();",
        );
    }

    /// Lets the page connect to the Pi again after `lose_the_pi`.
    pub fn reach_the_pi_again(&self) {
        self.run("window.WebSocket = window.zonkRealSocket;");
    }

    /// What the messages over the blocks say.
    pub fn wait_for_words(&self, words: &str) {
        self.wait_for(&format!(
            "return document.body?.innerText.includes({})",
            json!(words)
        ));
    }

    /// Makes a project on the Pi and opens it in the page.
    pub fn open_project(&self, name: &str, workspace: &Json) -> ProjectId {
        let project = self.store.create(name, &workspace.to_string()).unwrap();
        self.reopen(&project.id);
        project.id
    }

    /// Loads the page again with a project open.
    pub fn reopen(&self, id: &ProjectId) {
        self.go("/status");
        self.go(&format!("/#{id}"));
        self.wait_for("return document.querySelector('#run')?.disabled === false");
    }

    /// What another page is told about who has a project open: `someone_else` while a page has
    /// it open, and `nobody` once none has.
    pub fn editor_of(&self, id: &ProjectId) -> Json {
        let seen = zonk_web::testing::seen(&self.server.app, "another-page", Some(id.as_str()));
        seen.unwrap()["project"]["editor"].clone()
    }

    /// What is saved on the Pi, as text, because long stacks are nested too deep to read.
    pub fn saved_text(&self, id: &ProjectId) -> String {
        self.store.get(id).unwrap().workspace.get().to_owned()
    }

    /// What is saved on the Pi.
    pub fn saved(&self, id: &ProjectId) -> Json {
        let project = self.store.get(id).unwrap();
        serde_json::from_str(project.workspace.get()).unwrap()
    }

    /// Saves a picture of the page as text in base64, if `ZONK_PICTURES` names a folder.
    pub fn take_picture(&self, name: &str) {
        let Ok(folder) = env::var("ZONK_PICTURES") else {
            return;
        };
        let reply = ureq::get(format!("{}/screenshot", self.session))
            .call()
            .unwrap();
        let picture: Json = reply
            .into_body()
            .with_config()
            .limit(50_000_000)
            .read_json()
            .unwrap();
        let picture = picture["value"].as_str().unwrap();
        fs::write(format!("{folder}/{name}.b64"), picture).unwrap();
    }

    /// Waits until something is true on the Pi's side.
    pub fn until(&self, what: &str, ready: impl Fn() -> bool) {
        let began = Instant::now();
        while !ready() {
            assert!(began.elapsed() < PATIENCE, "never happened: {what}");
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        drop(ureq::delete(&self.session).call());
        drop(self.driver.kill());
        drop(self.driver.wait());
        self.server.stop();
    }
}

/// Where the page's console goes: a file beside the pictures, if there are any.
fn console() -> Stdio {
    env::var("ZONK_PICTURES").map_or_else(
        |_no_folder| Stdio::null(),
        |folder| {
            fs::File::create(format!("{folder}/console.txt"))
                .unwrap()
                .into()
        },
    )
}

/// A port that nothing is using. It is free again when this returns.
fn free_port() -> u16 {
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    port.local_addr().unwrap().port()
}

/// A running Zonk, without its pins.
struct Server {
    address: SocketAddr,
    app: Arc<Site>,
    stop: Option<oneshot::Sender<()>>,
    ended: Option<JoinHandle<()>>,
}

impl Server {
    fn start(
        board: &MemoryBoard,
        store: &Arc<Store>,
        folder: &Path,
        access: Access,
        port: u16,
        pathways: Vec<PathwayFiles>,
    ) -> Self {
        // The recorder keeps writing logs on its own thread.
        let (app, _recorder) = app_with_pathways(board, store, folder, access, pathways).unwrap();
        let (ready, address) = channel();
        let (stop, stopped) = oneshot::channel();
        let served = Arc::clone(&app);
        let app_to_start = Arc::clone(&app);
        let ended = thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            let done = runtime.block_on(serve(
                served,
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                port,
                |address| {
                    app_to_start.app().start_projects();
                    ready.send(address).unwrap();
                },
                async { stopped.await.unwrap_or_default() },
            ));
            done.unwrap();
        });
        Self {
            address: address.recv().unwrap(),
            app,
            stop: Some(stop),
            ended: Some(ended),
        }
    }

    fn stop(&mut self) {
        if let (Some(stop), Some(ended)) = (self.stop.take(), self.ended.take()) {
            stop.send(()).unwrap_or_default();
            ended.join().unwrap();
            self.app.app().shut_down().unwrap();
        }
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_button_drawn_again_between_finding_and_clicking_is_found_again() {
    let browser = Browser::open(Access::Code("rocket".into()), false);
    // A blank page, so nothing of the editor's, such as the list of projects, covers the button.
    browser.post("/url", &json!({ "url": "about:blank" }));
    browser.run(
        "const button = document.createElement('button');
         button.id = 'again';
         button.textContent = 'Again';
         button.style = 'position: fixed; top: 0; left: 0; width: 60px; height: 60px; z-index: 9999';
         button.onclick = () => { document.body.dataset.clicked = 'yes'; };
         document.body.append(button);",
    );
    let mut draws = 0;
    browser.act_on("#again", "click", &json!({}), |browser| {
        if draws == 0 {
            browser.run(
                "const old = document.querySelector('#again');
                 const fresh = old.cloneNode(true);
                 fresh.onclick = old.onclick;
                 old.replaceWith(fresh);",
            );
        }
        draws += 1;
    });
    assert_eq!(draws, 2, "found once, drawn again, then found again");
    browser.wait_for("return document.body.dataset.clicked === 'yes'");
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_button_drawn_again_just_after_press_finds_it_is_found_by_its_words_and_clicked_once() {
    let browser = Browser::open(Access::Code("rocket".into()), false);
    browser.post("/url", &json!({ "url": "about:blank" }));
    // The first time a test looks for the button, the page draws it again just after, as the
    // debugger draws each breakpoint's Remove button again ten times a second.
    browser.run(
        "window.clicks = 0;
         let drawn = false;
         const draw = () => {
             const button = document.createElement('button');
             button.textContent = 'Remove';
             button.style = 'position: fixed; top: 0; left: 0; width: 60px; height: 60px; z-index: 9999';
             button.onclick = () => { window.clicks += 1; };
             button.querySelector = (...asked) => {
                 if (!drawn) {
                     drawn = true;
                     queueMicrotask(() => button.replaceWith(draw()));
                 }
                 return Element.prototype.querySelector.apply(button, asked);
             };
             return button;
         };
         document.body.append(draw());",
    );
    browser.press("Remove");
    browser.wait_for("return window.clicks > 0");
    thread::sleep(Duration::from_millis(200));
    assert_eq!(browser.run("return window.clicks"), json!(1));
}
