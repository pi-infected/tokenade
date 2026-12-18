//! `attrib_recursive` — attrib recursive.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "attrib-recursive",
    50,
    5,
    |text: &str| text.lines().any(|l| l.len() > 3 && l.contains(":\\")),
    "A    C:\\Users\\user\\Documents\\file.txt"
);
