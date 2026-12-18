//! `cargo_test_no_run` — cargo test no run.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "cargo-test-no-run",
    30,
    5,
    |text: &str| text.contains("Finished") || text.contains("Executable"),
    "Finished test output"
);
