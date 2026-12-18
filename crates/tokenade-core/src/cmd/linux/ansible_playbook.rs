//! `ansible_playbook` — ansible-playbook task output: delegates to
//! [`crate::cmd::linux::ansible`].
//!
//! `ansible-playbook` prints the same task output as `ansible`, and the two
//! files were identical, banner label included: a second copy only ever costs
//! a fix.

crate::cmd::families::delegates_to!(crate::cmd::linux::ansible);
