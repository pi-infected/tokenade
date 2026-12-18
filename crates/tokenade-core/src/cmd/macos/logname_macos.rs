//! `logname_macos` — logname macos.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "logname-macos",
    60,
    5,
    |text: &str| text.trim().lines().next().is_some_and(|l| l.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.')),
    "root"
);
