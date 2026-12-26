//! What Zonk does with projects for whoever is using it: the editor's server today, and any
//! other program later. It has no web server and no pages.

mod app;
mod error;

pub use app::{App, PAGE_GONE, RunAction, Setup, Start, Warning, Watching};
pub use error::AppError;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::{CHOSEN_NAMES, every_error};
