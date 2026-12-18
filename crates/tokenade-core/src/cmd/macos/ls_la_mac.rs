//! `ls_la_mac` — ls la mac.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "ls-la-mac",
    50,
    5,
    |text: &str| text.lines().any(|l| l.starts_with(['-', 'd', 'l'])),
    "-rw-r--r--  1 user  staff  1234 Jan  1 12:00 file.txt"
);
