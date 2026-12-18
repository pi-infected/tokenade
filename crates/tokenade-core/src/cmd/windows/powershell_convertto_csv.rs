//! `powershell_convertto_csv` — powershell convertto csv.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "powershell-convertto-csv",
    50,
    5,
    |text: &str| text.lines().any(|l| l.contains(',') && l.len() > 3) || text.contains("Type"),
    "\"Name\",\"Status\",\"DisplayName\""
);
