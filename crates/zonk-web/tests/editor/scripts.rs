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
fn saving_keeps_changes_until_the_pi_has_them() {
    let browser = page();
    let found = browser.run(
        "const { Saver, unsent } = await import('/editor/saving.js');
         const kept = new Map();
         const storage = {
            getItem: (key) => kept.get(key) ?? null,
            setItem: (key, value) => kept.set(key, value),
            removeItem: (key) => kept.delete(key),
         };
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
         storage.setItem('zonk:unsent:b', 'not json');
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
