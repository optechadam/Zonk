//! The engine knows nothing about the board: only its pretend parts for tests do.

/// What this crate needs, as its `Cargo.toml` says it.
const NEEDS: &str = include_str!("../../Cargo.toml");

#[test]
fn the_engine_needs_the_board_only_for_its_test_helpers() {
    let board: Vec<&str> = NEEDS
        .lines()
        .filter(|line| line.starts_with("zonk-board"))
        .collect();
    assert_eq!(
        board,
        ["zonk-board = { workspace = true, optional = true }"]
    );
    let feature = NEEDS
        .lines()
        .find(|line| line.starts_with("test-fixtures"))
        .unwrap();
    assert!(feature.contains(r#""dep:zonk-board""#), "{feature}");
    // Nothing else turns it on.
    assert_eq!(NEEDS.matches("dep:zonk-board").count(), 1);
}
