//! `powershell_format_table` — powershell format table.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "powershell-format-table",
    50,
    5,
    |text: &str| text.lines().any(|l| l.chars().filter(|c| c.is_uppercase()).nth(2).is_some()),
    "Name   Status   DisplayName"
);
