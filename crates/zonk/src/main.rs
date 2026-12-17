//! Zonk: block coding for real buttons, buzzers, lights and sensors.

use std::io::{self, Write};

/// Version, license and source address of the running program.
fn about() -> String {
    format!(
        "zonk {}\nLicense: {}\nSource: {}",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_LICENSE"),
        env!("CARGO_PKG_REPOSITORY"),
    )
}

fn main() -> io::Result<()> {
    writeln!(io::stdout(), "{}", about())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_names_the_license_and_source() {
        let text = about();
        assert!(text.contains("AGPL-3.0-or-later"));
        assert!(text.contains("https://github.com/optechadam/Zonk"));
    }
}
