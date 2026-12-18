//! `ssh` — Windows OpenSSH client: delegates to [`crate::cmd::linux::ssh_cmd`].
//!
//! Same client, same `-v` debug lines to drop; the two files were identical
//! apart from this header, and a second copy only ever costs a fix.

crate::cmd::families::delegates_to!(crate::cmd::linux::ssh_cmd);
