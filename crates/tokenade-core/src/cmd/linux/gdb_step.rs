//! `gdb_step` — gdb step.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "gdb-step",
    50,
    5,
    |text: &str| text.contains("(gdb)") || text.contains("Breakpoint") || text.lines().any(|l| l.contains("at ") && l.contains(':')),
    "Breakpoint 1, main () at main.c:10"
);
