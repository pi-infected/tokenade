//! Folder trust that silently switches hooks off — reported, never granted.
//!
//! Claude Code skips EVERY hook, user-level ones included, in an interactive
//! session whose workspace trust was not accepted ("Skipping … hook execution
//! - workspace trust not accepted", read in its bundle 2026-10-06). Writing
//! the key would grant that consent in the user's name: tokenade only says it.

use super::*;

/// One spelling for a folder, whatever wrote it: Claude Code keys projects
/// with forward slashes on Windows (`D:/Work`, issue #22) while the cwd reads
/// `D:\Work`, and Windows paths ignore case.
fn trust_key(p: &str, windows: bool) -> String {
    let s = p.replace('\\', "/");
    let s = s.trim_end_matches('/');
    if windows {
        s.to_lowercase()
    } else {
        s.to_string()
    }
}

/// Is `dir` (or a parent) trusted in Claude Code's `.claude.json`?
fn claude_trusts(claude_json: &serde_json::Value, dir: &std::path::Path, windows: bool) -> bool {
    let Some(projects) = claude_json.get("projects").and_then(|p| p.as_object()) else {
        return false;
    };
    let trusted: std::collections::HashSet<String> = projects
        .iter()
        .filter(|(_, p)| p.get("hasTrustDialogAccepted").and_then(|b| b.as_bool()) == Some(true))
        .map(|(k, _)| trust_key(k, windows))
        .collect();
    // Walk the parents on the normalized string: `Path::ancestors` would not
    // split a backslash path on a Unix build, and the keys are already `/`.
    let mut d = trust_key(&dir.display().to_string(), windows);
    loop {
        if trusted.contains(&d) {
            return true;
        }
        match d.rfind('/') {
            Some(i) => d.truncate(i),
            None => return false,
        }
    }
}

pub(crate) fn check_claude_workspace_trust(
    home: &std::path::Path,
    cwd: &std::path::Path,
) -> Option<HealthCheckResult> {
    // The file Claude Code itself reads: `$CLAUDE_CONFIG_DIR/.claude.json`
    // when the variable is set (issue #22), `~/.claude.json` otherwise.
    let file = tokenade_core::platform::claude_dot_json_for(home);
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    if claude_trusts(&v, cwd, cfg!(windows)) {
        return None;
    }
    Some(hc(
        "claude-workspace-trust",
        CheckStatus::Info,
        format!("Claude Code has not trusted {} — in an interactive session here, it runs none of its hooks (tokenade's included)", cwd.display()),
        vec!["accept the trust prompt when Claude Code opens this folder; `claude -p` runs are not affected".into()],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trusted_parent_covers_the_folder_and_nothing_else_does() {
        let v = serde_json::json!({"projects": {"/work/repo": {"hasTrustDialogAccepted": true}, "/other": {"hasTrustDialogAccepted": false}}});
        assert!(claude_trusts(
            &v,
            std::path::Path::new("/work/repo/crates/x"),
            false
        ));
        assert!(!claude_trusts(
            &v,
            std::path::Path::new("/other/sub"),
            false
        ));
        assert!(!claude_trusts(
            &v,
            std::path::Path::new("/elsewhere"),
            false
        ));
        assert!(!claude_trusts(
            &v,
            std::path::Path::new("/work/repository"),
            false
        ));
    }

    // qcheck-test: family=functional item=22 covers=healthcheck/workspace_trust
    #[test]
    fn a_windows_folder_matches_the_forward_slash_key_claude_code_writes() {
        let v = serde_json::json!({"projects": {"D:/Work": {"hasTrustDialogAccepted": true}}});
        assert!(claude_trusts(&v, std::path::Path::new("D:\\Work"), true));
        assert!(claude_trusts(
            &v,
            std::path::Path::new("d:\\work\\sub"),
            true
        ));
        assert!(!claude_trusts(&v, std::path::Path::new("D:\\Other"), true));
        let root = serde_json::json!({"projects": {"D:/": {"hasTrustDialogAccepted": true}}});
        assert!(claude_trusts(&root, std::path::Path::new("D:\\Work"), true));
    }
}
