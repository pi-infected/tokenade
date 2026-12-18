//! `systemd_analyze_cat_config` — systemd analyze cat config.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "systemd-analyze-cat-config",
    50,
    5,
    |text: &str| text.contains('#') || text.contains('[') || text.lines().any(|l| l.trim().len() > 5 && (l.contains(':') || l.contains('=') || l.contains('.'))),
    "Original form: daily"
);
