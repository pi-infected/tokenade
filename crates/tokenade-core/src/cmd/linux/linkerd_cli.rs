//! `linkerd_cli` — linkerd cli.
//!
//! Form-aware: detects a columnar table (folds it, surfacing problem
//! rows) vs a plain listing (keeps head AND tail so the final outcome
//! line is never decapitated). Falls back to passthrough otherwise.
crate::cmd::families::table_or_head_tail_command!("linkerd-cli", 60, 5, "linkerd row(s)");
