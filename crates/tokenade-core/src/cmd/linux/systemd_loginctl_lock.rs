//! `systemd_loginctl_lock` — systemd loginctl lock.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "systemd-loginctl-lock",
    50,
    5,
    |text: &str| text.lines().any(|l| l.len() > 20 && (l.contains(':') || l.contains('['))),
    "2026-01-01T00:00:00Z INFO message"
);
