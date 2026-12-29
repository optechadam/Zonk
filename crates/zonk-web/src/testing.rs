//! The editor's app on a board in memory, for this crate's tests and for its tests in a real
//! browser, which get it with the `test-fixtures` feature.

use std::{
    path::Path,
    sync::{Arc, atomic::Ordering},
};

use zonk_board::{Board, MemoryBoard};
use zonk_errors::ZonkError;
use zonk_modules::Modules;
use zonk_runner::{NotSafeLogged, Recorder, Runner, record};
use zonk_store::{ProjectId, Store};
use zonk_wire::api::PageId;

use crate::{Access, PathwayFiles, Setup, Site};

/// The Pi's name in tests.
pub const NAME: &str = "zonk-07";

/// An app for a Pi called [`NAME`], with this board, these projects and these extra module
/// files, and the recorder writing its logs. Nothing is served yet.
///
/// # Errors
///
/// What [`record`] or [`Site::new`] gives.
pub fn app_on(
    board: &MemoryBoard,
    store: &Arc<Store>,
    folder: &Path,
    access: Access,
    module_files: &[(String, String)],
) -> Result<(Arc<Site>, Recorder), ZonkError> {
    let modules = Modules::read(module_files, &board.sockets());
    app_with(board, store, folder, access, modules)
}

/// [`app_on`], with modules the test has read, perhaps with drivers of its own.
///
/// # Errors
///
/// What [`record`] or [`Site::new`] gives.
pub fn app_with(
    board: &MemoryBoard,
    store: &Arc<Store>,
    folder: &Path,
    access: Access,
    modules: Modules,
) -> Result<(Arc<Site>, Recorder), ZonkError> {
    build(
        board,
        store,
        folder,
        access,
        modules,
        Vec::new(),
        Vec::new(),
    )
}

/// [`app_on`] with no extra module files, for a Pi that the network also gives these names.
///
/// # Errors
///
/// What [`record`] or [`Site::new`] gives.
pub fn app_with_names(
    board: &MemoryBoard,
    store: &Arc<Store>,
    folder: &Path,
    access: Access,
    names: &[&str],
) -> Result<(Arc<Site>, Recorder), ZonkError> {
    let modules = Modules::read(&[], &board.sockets());
    let names = names.iter().map(|&name| name.to_owned()).collect();
    build(board, store, folder, access, modules, Vec::new(), names)
}

/// [`app_on`] with no extra module files, and these pathways.
///
/// # Errors
///
/// What [`record`] or [`Site::new`] gives.
pub fn app_with_pathways(
    board: &MemoryBoard,
    store: &Arc<Store>,
    folder: &Path,
    access: Access,
    pathways: Vec<PathwayFiles>,
) -> Result<(Arc<Site>, Recorder), ZonkError> {
    let modules = Modules::read(&[], &board.sockets());
    build(board, store, folder, access, modules, pathways, Vec::new())
}

fn build(
    board: &MemoryBoard,
    store: &Arc<Store>,
    folder: &Path,
    access: Access,
    modules: Modules,
    pathways: Vec<PathwayFiles>,
    names: Vec<String>,
) -> Result<(Arc<Site>, Recorder), ZonkError> {
    let sockets = board.sockets();
    let runner = Runner::new(Ok(Arc::new(board.clone())), modules, &sockets, || {});
    let recorder = record(runner.listen(), Arc::clone(store), NotSafeLogged::default())?;
    let setup = Setup {
        name: NAME.into(),
        names,
        access,
        on_network: false,
        runner,
        sockets,
        store: Arc::clone(store),
        problems: Vec::new(),
        pathways,
    };
    let app = Site::new(setup, folder)?;
    Ok((Arc::new(app), recorder))
}

/// What page `page` sees now, with `project` open, as the live view sends it.
///
/// # Errors
///
/// What [`serde_json::to_value`] gives, which it never does for what a page sees.
///
/// # Panics
///
/// If `page` can't be the name of a page.
pub fn seen(
    app: &Site,
    page: &str,
    project: Option<&str>,
) -> serde_json::Result<serde_json::Value> {
    #[expect(clippy::expect_used, reason = "a test names its own pages")]
    let page: PageId = page.parse().expect("the name of a page");
    serde_json::to_value(app.app().seen(&page, project))
}

/// How many times pages have looked at what they see.
#[must_use]
pub fn looks(app: &Site) -> u64 {
    app.app().looks()
}

/// Makes Zonk tell pages that its live messages have this version, as a newer Zonk would.
pub fn set_live_version(app: &Site, version: u32) {
    app.live_version.store(version, Ordering::Relaxed);
}

/// Pretends that the page editing `id` went silent a while ago.
pub fn lose_page(app: &Site, id: &ProjectId) {
    app.app().lose_page(id);
}

/// The app's projects.
#[must_use]
pub fn store(app: &Site) -> &Arc<Store> {
    app.app().store()
}

/// What runs the app's projects.
#[must_use]
pub fn runner(app: &Site) -> &Runner {
    app.app().runner()
}
