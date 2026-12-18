//! `pipewire_cli` — pipewire cli.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "pipewire-cli",
    50,
    5,
    |text: &str| text.contains(':') || text.contains('.'),
    "inet 192.168.1.1/24"
);
