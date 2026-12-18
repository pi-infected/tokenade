//! `gdb_next` — gdb next.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "gdb-next",
    50,
    5,
    |text: &str| text.contains("(gdb)") || text.lines().any(|l| l.contains("at ") && l.contains(':')),
    "Breakpoint 1 at 0x7f: file main.c, line 10."
);
