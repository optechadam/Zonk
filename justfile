# Format all code
fmt:
    cargo fmt --all

# The second clippy pass checks the shipped build, which catches production dead code
lint:
    cargo shear --deny-warnings
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo clippy --locked --workspace -- -D warnings

# Every recipe that builds uses --locked, so an out-of-date Cargo.lock fails instead of changing
test:
    cargo nextest run --locked --workspace --no-tests=pass

# Tests the crates that build on any computer, as CI does on Windows and macOS. The Pi's own
# crates, zonk-hat and zonk, are left out, because they only build for the Pi. A new crate is
# tested here unless it is left out on purpose.
test-anywhere: util-alone web-alone lessons-alone brand-alone
    cargo nextest run --locked --no-tests=pass --no-fail-fast --workspace --exclude zonk --exclude zonk-hat

# Checks that zonk-util by itself builds without tokio, for a program that wants only its files
# and locks.
util-alone:
    cargo check --locked -p zonk-util
    cargo tree --locked -p zonk-util -e normal --prefix none | grep -c '^tokio ' | grep -qx 0

# Checks that the web server reaches the engine only through zonk-app. Its tests may use it.
web-alone:
    cargo tree --locked -p zonk-web -e normal --depth 1 --prefix none | grep -c '^zonk-engine ' | grep -qx 0

# Checks that zonk-lessons, on a teacher's own computer, reads pathways without the Pi's web
# server: no axum, no tokio and no zonk-web.
lessons-alone:
    cargo tree --locked -p zonk-lessons -e normal --prefix none | grep -cE '^(axum|tokio|zonk-web) ' | grep -qx 0

# Checks that zonk-brand makes the brand's files without building the engine. It takes the list
# of drawers from zonk-drawers.
brand-alone:
    cargo tree --locked -p zonk-brand -e normal --prefix none | grep -c '^zonk-engine ' | grep -qx 0

# Tries the editor in a real browser. Needs Firefox and geckodriver
test-editor:
    cargo nextest run --locked -p zonk-web --test editor --run-ignored only --no-fail-fast

test-doc:
    cargo test --locked --workspace --doc

# Stores again the copies of what each module block is and does, after a change that is meant
store:
    ZONK_STORE=1 cargo nextest run --locked -p zonk-web --lib stored::

# Build the program for the Raspberry Pi
build-pi:
    cargo build --release --locked --target aarch64-unknown-linux-gnu -p zonk

# Make the package that installs Zonk on a Pi, in target/package
package: build-pi
    packaging/build.sh target/aarch64-unknown-linux-gnu/release/zonk "$(cargo pkgid -p zonk | sed 's/.*[#@]//')" arm64 target/package

# Checks the package and the service without installing them, the check for release tags and the
# coverage check for each crate. Needs Debian or Ubuntu, with jq
test-package:
    packaging/test.sh
    packaging/test-release.sh
    packaging/test-coverage.sh

deny:
    cargo deny --locked check

# Rebuilds brand/tokens.css and brand/blockly-theme.js from brand/tokens.json.
tokens:
    cargo run -q -p zonk-brand

# The code that only works with a real Pi: the pin and I2C calls, the LED strip's registers, and
# `zonk test`
coverage_left_out := 'zonk-hat/src/hardware\.rs|zonk-hat/src/strip/pi\.rs|zonk/src/hardware_test\.rs'

# Fails under 90% of lines, in all and in any one crate. Runs the tests once, then prints a line
# for each crate from the same run.
coverage:
    cargo llvm-cov nextest --locked --profile ci --workspace --no-tests=pass --fail-under-lines 90 --ignore-filename-regex '{{ coverage_left_out }}'
    cargo llvm-cov report --json --summary-only --ignore-filename-regex '{{ coverage_left_out }}' --output-path target/coverage.json
    packaging/coverage-by-crate.sh target/coverage.json
