# Format all code
fmt:
    cargo fmt --all

# The second clippy pass checks the shipped build, which catches production dead code
lint:
    cargo shear --deny-warnings
    cargo clippy --workspace --all-targets --all-features -- -D warnings
    cargo clippy --workspace -- -D warnings

test:
    cargo nextest run --workspace --no-tests=pass

test-doc:
    cargo test --workspace --doc

# Build the program for the Raspberry Pi
build-pi:
    cargo build --release --locked --target aarch64-unknown-linux-gnu -p zonk

deny:
    cargo deny --locked check

coverage:
    cargo llvm-cov nextest --profile ci --workspace --no-tests=pass
