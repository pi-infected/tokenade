//! **The state the spec talks about, read back from the disk.**
//!
//! `spec/spec.qnt` numbers the rules files and calls a block "none", "old" or
//! "current"; the disk has paths and text. The model-based test compares the
//! two after every step of the real binary.

use super::*;
use crate::detect::Agent;

/// One global rules file, as the spec describes it.
#[derive(serde::Serialize)]
pub struct RuleFile {
    pub exists: bool,
    pub block: &'static str,
    pub user: bool,
}

/// The install, as the spec describes it.
#[derive(serde::Serialize)]
pub struct Install {
    pub installed: bool,
    pub only: String,
    pub grok: bool,
}

/// Spec file 1: Claude Code's; 2: Codex's; 3: Grok's own.
// @biz load: files
pub fn load_rule_file(id: i64) -> Option<RuleFile> {
    let agent = match id {
        1 => Agent::ClaudeCode,
        2 => Agent::Codex,
        3 => Agent::Grok,
        _ => return None,
    };
    let path = global_rule_file(agent, &crate::platform::home_dir()?)?;
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Some(RuleFile {
            exists: false,
            block: "none",
            user: false,
        });
    };
    let (before, after, _) = take_user_sides(&text);
    Some(RuleFile {
        exists: true,
        block: block_age(&text),
        user: !before.trim().is_empty() || !after.trim().is_empty(),
    })
}

/// "current" when every line between the markers is a line this build writes.
fn block_age(text: &str) -> &'static str {
    let (Some(start), Some(end)) = (text.find(SCAFFOLD_MARKER), text.find(SCAFFOLD_END_MARKER))
    else {
        return "none";
    };
    let known = lesson_lines();
    let body = text.get(start + SCAFFOLD_MARKER.len()..end).unwrap_or("");
    let current = body
        .lines()
        .map(str::trim)
        .all(|l| l.is_empty() || known.contains(l));
    if current {
        "current"
    } else {
        "old"
    }
}

/// The one install of this machine; the spec numbers it, the files do not.
// @biz load: installs
pub fn load_install(_id: i64) -> Option<Install> {
    let home = crate::platform::home_dir()?;
    Some(Install {
        installed: crate::install_state::installed_ever(&home),
        only: crate::install_state::saved_only(&home).unwrap_or_else(|| "all".to_string()),
        grok: agent_home_present(Agent::Grok, &home),
    })
}
