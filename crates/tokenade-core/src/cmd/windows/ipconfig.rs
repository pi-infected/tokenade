//! `ipconfig` — ipconfig.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "ipconfig",
    50,
    5,
    |text: &str| text.contains("IP Configuration") || text.contains("IPv4 Address"),
    "IPv4 Address. . . . . . . . . . . : 192.168.1.100"
);
