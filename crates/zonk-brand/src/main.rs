//! Rebuilds the brand's CSS and Blockly theme. Run from the top of the repository: `just tokens`.

use std::{path::Path, process::ExitCode};

fn main() -> ExitCode {
    match zonk_brand::rebuild(Path::new("brand")) {
        Ok(()) => {
            println!("wrote brand/tokens.css and brand/blockly-theme.js");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
