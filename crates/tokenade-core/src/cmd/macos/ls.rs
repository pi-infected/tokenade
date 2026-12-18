//! `ls` — ls.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "ls",
    60,
    5,
    |text: &str| text.contains("total") || text.contains("gesamt") || text.lines().any(|l| l.starts_with(['-', 'd', 'l'])),
    "total 12"
);
