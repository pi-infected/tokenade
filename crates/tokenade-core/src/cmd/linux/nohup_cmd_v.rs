//! `nohup_cmd_v` — nohup cmd v.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "nohup-cmd-v",
    50,
    5,
    |text: &str| text.contains("nohup") || text.contains("ignoring input") || text.lines().any(|l| l.starts_with("nohup:")),
    "nohup: ignoring input and appending output to 'nohup.out'"
);
