//! `systeminfo` — systeminfo.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "systeminfo",
    50,
    5,
    |text: &str| text.contains("Host Name") || text.contains("OS Name"),
    "Host Name:                 MYCOMPUTER"
);
