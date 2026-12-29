//! The page's scripts on their own, inside the browser.

use serde_json::json;
use zonk_web::Access;

use crate::browser::Browser;

fn page() -> Browser {
    let browser = Browser::open(Access::Open, false);
    browser.wait_for_words("Pick a project");
    browser
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn morse_is_tidied_and_spelled() {
    let browser = page();
    let found = browser.run(
        "const { spell, tidy } = await import('/editor/morse.js');
         return [
            spell('... --- ...'), spell('.... ../--. ---'), spell('.-.-.-'), spell(''),
            tidy('… — …'), tidy('–·x'), tidy('.'.repeat(500)).length,
         ];",
    );
    assert_eq!(
        found,
        json!(["SOS", "HI GO", "?", "", "... -- ...", "-.", 200])
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn notes_are_read_written_and_placed() {
    let browser = page();
    let found = browser.run(
        "const { NOTES, freeName, place, readNotes, useNotes, writeNotes } = await import('/editor/tunes.js');
         useNotes((await (await fetch('/api/blocks')).json()).notes);
         const again = (text) => { const notes = readNotes(text); return notes && writeNotes(notes); };
         const put = (text, note) => writeNotes(place(readNotes(text), note));
         return {
            notes: [NOTES.length, NOTES[0], NOTES.at(-1)],
            kept: again('E4:1 R:0.5  g#4:1.5'),
            refused: ['E4', 'E4:0', 'E4:0.3', 'H4:1', 'C8:1', 'E4:1:2', 'C4:65'].map(again),
            full: again('C4:64'),
            over: put('C4:2', { note: 'E4', at: 2, squares: 1 }),
            late: put('', { note: 'E4', at: 127, squares: 9 }),
            names: [freeName([]), freeName([{ name: 'Tune 1' }])],
         };",
    );
    assert_eq!(found["notes"], json!([49, "C7", "C3"]));
    assert_eq!(found["kept"], "E4:1 R:0.5 G#4:1.5");
    assert_eq!(
        found["refused"],
        json!([null, null, null, null, null, null, null])
    );
    assert_eq!(found["full"], "C4:64");
    assert_eq!(found["over"], "C4:1 E4:0.5");
    assert_eq!(found["late"], "R:63.5 E4:0.5");
    assert_eq!(found["names"], json!(["tune 1", "tune 2"]));
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn what_the_page_keeps_is_named_zonk_colon_and_old_names_move_over() {
    let browser = page();
    let found = browser.run(
        "const { Kept } = await import('/editor/kept.js');
         const held = new Map([['zonk-side', 'debugger'], ['zonk-size', 'old'], ['zonk:size', 'new'],
                               ['zonk-gone', 'x'], ['zonk:gone', 'y'], ['zonk-redone', 'a']]);
         const kept = new Kept({
            getItem: (key) => held.get(key) ?? null,
            setItem: (key, value) => held.set(key, value),
            removeItem: (key) => held.delete(key),
         });
         const out = {};
         // An old name is read, and moved to the new one.
         out.moved = kept.get('side');
         // The new name wins over an old one.
         out.newer = kept.get('size');
         out.missing = kept.get('nothing');
         kept.remove('gone');
         kept.set('redone', 2);
         kept.setJson('list', ['a', 'b']);
         out.list = kept.json('list');
         held.set('zonk:broken', '{');
         out.broken = kept.json('broken');
         out.none = kept.json('nothing');
         out.held = Object.fromEntries(held);
         return out;",
    );
    assert_eq!(found["moved"], "debugger");
    assert_eq!(found["newer"], "new");
    assert_eq!(found["missing"], json!(null));
    assert_eq!(found["list"], json!(["a", "b"]));
    assert_eq!(found["broken"], json!(null));
    assert_eq!(found["none"], json!(null));
    assert_eq!(
        found["held"],
        json!({
            "zonk:side": "debugger",
            "zonk-size": "old",
            "zonk:size": "new",
            "zonk:redone": "2",
            "zonk:list": "[\"a\",\"b\"]",
            "zonk:broken": "{",
        })
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_change_made_while_a_save_is_on_its_way_is_kept_with_what_was_sent() {
    let browser = page();
    let found = browser.run(
        "const { Saver, unsent, leftToSend } = await import('/editor/saving.js');
         const { Kept } = await import('/editor/kept.js');
         const held = new Map();
         const storage = new Kept({
            getItem: (key) => held.get(key) ?? null,
            setItem: (key, value) => held.set(key, value),
            removeItem: (key) => held.delete(key),
         });
         let arrive;
         const saver = new Saver({
            id: 'a', revision: 4, storage, show: () => {}, lost: () => {},
            send: (revision) => new Promise((done) => { arrive = () => done(revision + 1); }),
         });
         const out = {};
         saver.changed({ n: 1 });
         const sending = saver.flush();
         out.sending = unsent('a', storage);
         saver.changed({ n: 2 });
         out.changed = unsent('a', storage);
         arrive();
         await new Promise((done) => setTimeout(done, 0));
         out.heard = unsent('a', storage);
         arrive();
         await sending;
         out.done = unsent('a', storage);
         const left = { revision: 4, workspace: { n: 2 }, sent: { n: 1 } };
         out.send = {
            same: leftToSend(left, 4, { n: 0 }),
            arrived: leftToSend(left, 5, { n: 1 }),
            unheard: leftToSend({ revision: 4, workspace: { n: 1 } }, 5, { n: 1 }),
            other: leftToSend(left, 5, { n: 9 }),
            later: leftToSend(left, 6, { n: 1 }),
            plain: leftToSend({ revision: 4, workspace: { n: 2 } }, 5, { n: 1 }),
         };
         return out;",
    );
    assert_eq!(
        found["sending"],
        json!({ "revision": 4, "workspace": { "n": 1 } })
    );
    assert_eq!(
        found["changed"],
        json!({ "revision": 4, "workspace": { "n": 2 }, "sent": { "n": 1 } })
    );
    assert_eq!(
        found["heard"],
        json!({ "revision": 5, "workspace": { "n": 2 } })
    );
    assert_eq!(found["done"], json!(null));
    let old = json!({ "revision": 4, "workspace": { "n": 2 } });
    let new = json!({ "revision": 5, "workspace": { "n": 2 } });
    assert_eq!(
        found["send"],
        json!({
            "same": old, "arrived": new, "unheard": null,
            // Refused by the Pi, which keeps them as a checkpoint.
            "other": old, "later": old, "plain": old,
        })
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_change_made_after_a_save_whose_answer_was_lost_is_still_saved() {
    let browser = page();
    let found = browser.run(
        "const { Saver, unsent } = await import('/editor/saving.js');
         const { Kept } = await import('/editor/kept.js');
         const held = new Map();
         const storage = new Kept({
            getItem: (key) => held.get(key) ?? null,
            setItem: (key, value) => held.set(key, value),
            removeItem: (key) => held.delete(key),
         });
         // The Pi, as its store answers: the same blocks again change nothing, and blocks sent
         // from an old revision are refused.
         const same = (one, other) => JSON.stringify(one) === JSON.stringify(other);
         const fails = (code) => { throw Object.assign(new Error(code), { code }); };
         const run = async (arrives) => {
            const pi = { revision: 4, workspace: { n: 0 } };
            const sent = [];
            const lost = [];
            let reach = 'yes';
            const saver = new Saver({
               id: 'a', revision: 4, storage, show: () => {},
               lost: (error) => lost.push(error.code),
               send: async (revision, workspace) => {
                  sent.push([revision, workspace]);
                  if (reach === 'no') fails('offline');
                  if (!same(workspace, pi.workspace)) {
                     if (revision !== pi.revision) fails('project_changed');
                     pi.revision += 1;
                     pi.workspace = workspace;
                  }
                  if (reach === 'answer lost') fails('offline');
                  return pi.revision;
               },
            });
            reach = arrives ? 'answer lost' : 'no';
            saver.changed({ n: 1 });
            await saver.flush().catch(() => {});
            const kept = unsent('a', storage);
            saver.changed({ n: 2 });
            reach = 'yes';
            await saver.flush().catch(() => {});
            return { pi, sent, lost, kept, left: unsent('a', storage), revision: saver.revision, waiting: saver.waiting };
         };
         return { arrived: await run(true), never: await run(false) };",
    );
    for case in ["arrived", "never"] {
        let found = &found[case];
        assert_eq!(found["lost"], json!([]), "{case}");
        assert_eq!(
            found["pi"],
            json!({ "revision": 6, "workspace": { "n": 2 } }),
            "{case}"
        );
        assert_eq!(found["revision"], 6, "{case}");
        assert_eq!(found["waiting"], false, "{case}");
        assert_eq!(found["left"], json!(null), "{case}");
        // What may have arrived is sent again as it was, then the change made after it.
        assert_eq!(
            found["sent"],
            json!([[4, { "n": 1 }], [4, { "n": 1 }], [5, { "n": 2 }]]),
            "{case}"
        );
        assert_eq!(
            found["kept"],
            json!({ "revision": 4, "workspace": { "n": 1 } }),
            "{case}"
        );
    }
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn saving_keeps_changes_until_the_pi_has_them() {
    let browser = page();
    let found = browser.run(
        "const { Saver, unsent } = await import('/editor/saving.js');
         const { Kept } = await import('/editor/kept.js');
         const held = new Map();
         const raw = {
            getItem: (key) => held.get(key) ?? null,
            setItem: (key, value) => held.set(key, value),
            removeItem: (key) => held.delete(key),
         };
         const storage = new Kept(raw);
         const sent = [];
         const shown = [];
         const lost = [];
         let answer = async (revision) => revision + 1;
         const saver = new Saver({
            id: 'a', revision: 4, storage,
            send: async (revision, workspace) => { sent.push([revision, workspace]); return answer(revision); },
            show: (state) => shown.push(state),
            lost: (error) => lost.push(error.code),
         });
         const fails = (code) => async () => { throw Object.assign(new Error(code), { code }); };
         const out = {};
         saver.changed({ n: 1 });
         saver.changed({ n: 2 });
         out.before = unsent('a', storage);
         await saver.flush();
         out.after = unsent('a', storage);
         answer = fails('offline');
         saver.changed({ n: 3 });
         await saver.flush().catch(() => {});
         out.offline = [unsent('a', storage), saver.waiting];
         answer = async (revision) => revision + 1;
         await saver.flush();
         answer = fails('project_changed');
         saver.changed({ n: 4 });
         await saver.flush().catch(() => {});
         out.refused = unsent('a', storage);
         raw.setItem('zonk:unsent:b', 'not json');
         out.broken = unsent('b', storage);
         return { ...out, sent, shown, lost };",
    );
    assert_eq!(
        found["before"],
        json!({ "revision": 4, "workspace": { "n": 2 } })
    );
    assert_eq!(found["after"], json!(null));
    assert_eq!(
        found["offline"],
        json!([{ "revision": 5, "workspace": { "n": 3 } }, true])
    );
    assert_eq!(found["refused"], json!(null));
    assert_eq!(found["broken"], json!(null));
    assert_eq!(
        found["sent"],
        json!([[4, { "n": 2 }], [5, { "n": 3 }], [5, { "n": 3 }], [6, { "n": 4 }]])
    );
    assert_eq!(found["lost"], json!(["project_changed"]));
    assert!(
        found["shown"]
            .as_array()
            .unwrap()
            .contains(&json!("offline"))
    );
}

/// A made-up Pi and clock for a `Saver`, which the script after it drives. `fails(code)` makes
/// `send` throw that code, and `answer = ok` makes it work again.
const SAVER_BENCH: &str = "
    const { Saver, unsent } = await import('/editor/saving.js');
    const { Kept } = await import('/editor/kept.js');
    const held = new Map();
    const storage = new Kept({
       getItem: (key) => held.get(key) ?? null,
       setItem: (key, value) => held.set(key, value),
       removeItem: (key) => held.delete(key),
    });
    const sent = [];
    const shown = [];
    const waits = [];
    const timers = [];
    const ok = async (revision) => revision + 1;
    const fails = (code) => async () => { throw Object.assign(new Error(`words for ${code}`), { code }); };
    let answer = ok;
    const saver = new Saver({
       id: 'a', revision: 4, storage, lost: () => {},
       send: async (revision, workspace) => { sent.push([revision, workspace]); return answer(revision); },
       show: (state, error) => shown.push([state, error?.code ?? null, error?.message ?? null]),
       timer: (action, wait) => { waits.push(wait); timers.push(action); return () => {}; },
    });
    const tick = () => new Promise((done) => setTimeout(done, 0));
";

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_project_too_big_to_save_waits_for_a_change() {
    let browser = page();
    let found = browser.run(&format!(
        "{SAVER_BENCH}
         const out = {{}};
         answer = fails('project_too_big');
         saver.changed({{ n: 1 }});
         await saver.flush().catch(() => {{}});
         out.failed = {{
            shown: [...shown], sent: sent.length, waits: [...waits],
            kept: unsent('a', storage), waiting: saver.waiting,
         }};
         // Pressing ZONK! sends them again.
         await saver.flush().catch(() => {{}});
         out.again = {{ sent: sent.length, waits: [...waits] }};
         // A change goes in their place.
         answer = ok;
         saver.changed({{ n: 2 }});
         await saver.flush();
         out.changed = {{ sent, kept: unsent('a', storage), last: shown.at(-1) }};
         return out;"
    ));
    let words = json!(["failed", "project_too_big", "words for project_too_big"]);
    assert_eq!(
        found["failed"],
        json!({
            "shown": [["saved", null, null], ["saving", null, null], words],
            "sent": 1,
            // Only the wait after the change: nothing sends the same blocks again by itself.
            "waits": [2000],
            "kept": { "revision": 4, "workspace": { "n": 1 } },
            "waiting": true,
        })
    );
    assert_eq!(found["again"], json!({ "sent": 2, "waits": [2000] }));
    assert_eq!(
        found["changed"],
        json!({
            "sent": [[4, { "n": 1 }], [4, { "n": 1 }], [4, { "n": 2 }]],
            "kept": null,
            "last": ["saved", null, null],
        })
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_save_the_pi_fails_is_tried_again_later_each_time_but_offline_every_few_seconds() {
    let browser = page();
    let found = browser.run(&format!(
        "{SAVER_BENCH}
         const out = {{}};
         answer = fails('disk_trouble');
         saver.changed({{ n: 1 }});
         waits.length = 0;
         for (let i = 0; i < 7; i++) await saver.flush().catch(() => {{}});
         out.failing = {{ waits: [...waits], last: shown.at(-1), kept: unsent('a', storage) }};
         // The timer sends them again by itself.
         timers.at(-1)();
         await tick();
         out.timed = sent.length;
         answer = ok;
         await saver.flush();
         out.saved = {{ last: shown.at(-1), kept: unsent('a', storage) }};
         // A save that works starts the waits over.
         answer = fails('disk_trouble');
         saver.changed({{ n: 2 }});
         waits.length = 0;
         await saver.flush().catch(() => {{}});
         out.over = [...waits];
         answer = fails('offline');
         waits.length = 0;
         for (let i = 0; i < 3; i++) await saver.flush().catch(() => {{}});
         timers.at(-1)();
         await tick();
         out.offline = {{ waits: [...waits], last: shown.at(-1)[0], sent: sent.length }};
         return out;"
    ));
    assert_eq!(
        found["failing"],
        json!({
            "waits": [3000, 6000, 12000, 24000, 48000, 60000, 60000],
            "last": ["failed", "disk_trouble", "words for disk_trouble"],
            "kept": { "revision": 4, "workspace": { "n": 1 } },
        })
    );
    assert_eq!(found["timed"], 8);
    assert_eq!(
        found["saved"],
        json!({ "last": ["saved", null, null], "kept": null })
    );
    assert_eq!(found["over"], json!([3000]));
    assert_eq!(
        found["offline"],
        json!({ "waits": [3000, 3000, 3000, 3000], "last": "offline", "sent": 14 })
    );
}

#[test]
#[ignore = "needs Firefox and geckodriver: just test-editor"]
fn a_live_message_goes_to_whoever_asked_for_its_kind() {
    let browser = page();
    let found = browser.run(
        "const sockets = [];
         globalThis.WebSocket = class {
            static OPEN = 1;
            readyState = 1;
            sent = [];
            constructor(url) { this.url = url; sockets.push(this); }
            send(text) { this.sent.push(JSON.parse(text)); }
            close() {}
         };
         const { Live, VERSION } = await import('/editor/live.js');
         const heard = [];
         let outdated = 0;
         const live = new Live({ outdated: () => { outdated += 1; } });
         live.on('seen', (message) => heard.push(['first', message.asked]));
         live.on('seen', (message) => heard.push(['second', message.asked]));
         live.on('other', (message) => heard.push(['other', message.words]));
         const [socket] = sockets;
         const say = (message) => socket.onmessage({ data: JSON.stringify(message) });
         socket.onopen();
         live.watch('a');
         say({ kind: 'seen', version: VERSION, asked: 'a' });
         say({ kind: 'wave', at: 'everyone' });
         say({ kind: 'other', words: 'hi' });
         say({ kind: 'seen', asked: 'b' });
         const before = [...heard];
         say({ kind: 'seen', version: VERSION + 1, asked: 'c' });
         say({ kind: 'seen', asked: 'd' });
         return { before, after: heard.length, outdated, sent: socket.sent, url: socket.url.includes('/api/live?page=') };",
    );
    assert_eq!(
        found,
        json!({
            "before": [
                ["first", "a"], ["second", "a"], ["other", "hi"], ["first", "b"], ["second", "b"],
            ],
            // After a version it doesn't know, the page hands nothing out.
            "after": 5,
            "outdated": 1,
            "sent": [
                { "kind": "watching", "project": null },
                { "kind": "watching", "project": "a" },
            ],
            "url": true,
        })
    );
}
