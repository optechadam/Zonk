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

deny:
    cargo deny --locked check

coverage:
    cargo llvm-cov nextest --profile ci --workspace --no-tests=pass
