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

/// Install 1 is this machine, the only one there is.
// @biz load: installs
pub fn load_install(id: i64) -> Option<Install> {
    if id != 1 {
        return None;
    }
    let home = crate::platform::home_dir()?;
    Some(Install {
        installed: crate::install_state::installed_ever(&home),
        only: crate::install_state::saved_only(&home).unwrap_or_else(|| "all".to_string()),
        grok: agent_home_present(Agent::Grok, &home),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the model-based test reads must say what the disk says, or the
    /// test proves nothing.
    // qcheck-test: family=formal
    #[test]
    fn the_spec_state_is_what_the_disk_holds() {
        let home = crate::platform::ScratchHome::new("observed_");
        for dir in [".claude", ".codex"] {
            std::fs::create_dir_all(home.path().join(dir)).unwrap();
        }
        let file = |id| {
            let f = load_rule_file(id).unwrap();
            (f.exists, f.block, f.user)
        };
        assert_eq!(file(1), (false, "none", false));
        assert_eq!(file(2), (false, "none", false));
        assert!(load_rule_file(4).is_none() && load_install(2).is_none());
        // A rules file of the user's own, with no Tokenade block in it.
        let codex = global_rule_file(Agent::Codex, home.path()).unwrap();
        std::fs::write(&codex, "My own Codex notes.\n").unwrap();
        assert_eq!(file(2), (true, "none", true));
        std::fs::remove_file(&codex).unwrap();
        let before = load_install(1).unwrap();
        assert!(!before.installed && before.only == "all" && !before.grok);

        crate::install_state::ensure_install_sentinel(home.path());
        ensure_global_rules(Some(home.path()));
        assert_eq!(file(1), (true, "current", false));
        assert_eq!(file(3), (false, "none", false));
        let claude = global_rule_file(Agent::ClaudeCode, home.path()).unwrap();
        let text = std::fs::read_to_string(&claude).unwrap().replace(
            SCAFFOLD_END_MARKER,
            &format!("An older line.\n{SCAFFOLD_END_MARKER}"),
        );
        std::fs::write(&claude, format!("{text}\nMy own rule.\n")).unwrap();
        assert_eq!(file(1), (true, "old", true));
        assert!(load_install(1).unwrap().installed);
    }
}
