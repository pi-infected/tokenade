//! `ls_R` — ls R.
//!
//! Form-aware: detects a columnar table (folds it, surfacing problem
//! rows) vs a plain listing (keeps head AND tail so the final outcome
//! line is never decapitated). Falls back to passthrough otherwise.
crate::cmd::families::table_or_head_tail_command!("ls-R", 200, 5, "ls -R row(s)");
