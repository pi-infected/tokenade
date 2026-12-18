//! `klist` — klist.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "klist",
    50,
    5,
    |text: &str| text.contains("Credentials cache") || text.contains("Principal") || text.contains("Ticket cache"),
    "Ticket cache: FILE:/tmp/krb5cc_1000"
);
