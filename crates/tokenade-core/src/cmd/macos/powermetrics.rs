//! `powermetrics` — powermetrics.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "powermetrics",
    50,
    5,
    |text: &str| text.contains("CPU") || text.contains("power") || text.contains("usage"),
    "CPU Power: 1234 mW"
);
