//! `date` — date.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "date",
    50,
    5,
    |text: &str| text.lines().any(|l| l.len() > 5 && (l.contains(':') || l.contains(' '))),
    "Sun Jan  1 00:00:00 UTC 2026"
);
