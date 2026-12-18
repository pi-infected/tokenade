//! `gdb_print` — gdb print.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "gdb-print",
    50,
    5,
    |text: &str| text.contains("(gdb)") || text.contains('$') || text.lines().any(|l| l.starts_with('$')),
    "$1 = 42"
);
