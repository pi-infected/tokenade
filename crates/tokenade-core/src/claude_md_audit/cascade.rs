//! **Which files does the agent REALLY load?**
//!
//! The cascade is not a convention: each agent has its own, and what the
//! user thinks gets loaded is not what is loaded. Auditing the wrong
//! set of files returns a verdict on a prefix that does not exist.
//!
//! Hence a table per agent rather than a name heuristic: a heuristic
//! that is wrong is wrong SILENTLY, and a mute audit reads as a clean
//! audit.

use super::*;

/// Compute the candidate cascade file paths for a working directory,
/// in load order: global user file first, then ancestor directories
/// from the filesystem root down to `start`. Pure path arithmetic — does
/// not touch the filesystem, so callers must filter to existing files.
///
/// For each directory we consider both `CLAUDE.md` and `.claude/CLAUDE.md`.
pub fn cascade_paths(start: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    // Absolutise FIRST. The cascade is the ancestor chain, and `Path::ancestors`
    // is textual: given a relative `start` it stops at the relative root, so the
    // walk both misses everything above it and emits two spellings of the same
    // file. Measured 2026-09-02 from this repo:
    //
    //   tokenade audit-claude-md            → 6 files, 11 810 tokens  (correct)
    //   tokenade audit-claude-md .          → 5 rows, `CLAUDE.md` AND `./CLAUDE.md`
    //   tokenade audit-claude-md ../tokenade → 6 files,  3 783 tokens
    //
    // The relative forms under-report the always-resident prefix by ~8 000
    // tokens (the 9 745-token `~/CLAUDE.md` is simply never visited) while the
    // duplicated spellings inflate the "duplicated across files" figure with a
    // file compared against itself — the audit then advises hoisting content
    // that already lives in exactly one place. The command documents an
    // optional positional directory, so a relative one is a supported input.
    //
    // `canonicalize` resolves `.`, `..` and symlinks; it needs the directory to
    // exist, and a non-existent one keeps the caller's path rather than
    // silently auditing somewhere else.
    let start_owned;
    let start: &Path = match start.canonicalize() {
        Ok(p) => {
            start_owned = p;
            &start_owned
        }
        Err(_) => start,
    };
    let mut out: Vec<PathBuf> = Vec::new();
    let push = |p: PathBuf, out: &mut Vec<PathBuf>| {
        if !out.contains(&p) {
            out.push(p);
        }
    };

    // 1. Global user instructions.
    if let Some(h) = home {
        push(
            crate::platform::claude_config_dir_for(h).join("CLAUDE.md"),
            &mut out,
        );
    }

    // 2. Ancestor chain, root -> start (nearest last).
    let ancestors: Vec<&Path> = start.ancestors().collect();
    for dir in ancestors.into_iter().rev() {
        push(dir.join("CLAUDE.md"), &mut out);
        push(dir.join(".claude").join("CLAUDE.md"), &mut out);
    }

    out
}

/// Returns rules-file paths for `agent`, from global to project-local.
/// Mirrors the CLAUDE.md cascade for Claude Code; other agents use their
/// own per-agent convention (.cursorrules, .clinerules, AGENTS.md, etc.).
/// **DECLARED RESERVE.** No production caller: the audit only walks
/// Claude Code's cascade today. The other agents' table is
/// kept because it is the SURVEY of their conventions — redoing it costs
/// a read of each agent, keeping it costs 200 lines.
#[cfg(test)]
pub(crate) fn rules_files_for_agent(
    agent: &crate::detect::Agent,
    start: &Path,
    home: Option<&Path>,
) -> Vec<PathBuf> {
    use crate::detect::Agent;

    match agent {
        // T3 drives Claude with user+project settingSources — same cascade.
        Agent::ClaudeCode | Agent::T3Code | Agent::Unknown => cascade_paths(start, home),

        Agent::Cursor => layered(
            start,
            home,
            &[&[".cursor", "rules"], &[".cursorrules"]],
            &[&[".cursorrules"], &["cursor.md"]],
        ),

        // cline.bot docs: global `~/.cline/rules/` (+ `~/Documents/Cline/Rules`,
        // `~/.agents/AGENTS.md`). Workspace `.clinerules/` / `.cline/rules/`.
        // `~/.clinerules` is not the global location.
        Agent::Cline => layered(
            start,
            home,
            &[&[".cline", "rules"], &[".agents", "AGENTS.md"]],
            &[&[".clinerules"], &[".cline", "rules"], &["AGENTS.md"]],
        ),

        // Same file, read by both halves of the product: the CLI and the VS
        // Code extension each look for `.github/copilot-instructions.md`.
        // Splitting the agent at rank 4 does not split its rules cascade.
        Agent::Copilot | Agent::CopilotVsCode => {
            layered(start, None, &[], &[&[".github", "copilot-instructions.md"]])
        }

        // Devin Desktop (Windsurf fork): global
        // `~/.codeium/windsurf/memories/global_rules.md`, project `.windsurfrules`
        // and `AGENTS.md` (nested included) — read in its installed bundle.
        Agent::DevinDesktop => layered(
            start,
            home,
            &[&[".codeium", "windsurf", "memories", "global_rules.md"]],
            &[&[".windsurfrules"], &["AGENTS.md"]],
        ),

        // Global is `$CODEX_HOME/AGENTS.md` (default `~/.codex/AGENTS.md`),
        // not `~/AGENTS.md`. Binary 0.147.0: « Failed to read global
        // AGENTS.md instructions from `..` » via `codex-home`.
        Agent::Codex => layered(start, home, &[&[".codex", "AGENTS.md"]], &[&["AGENTS.md"]]),

        // Factory Droid: personal dir `~/.factory/` (docs.factory.ai), plus
        // AGENTS.md / CLAUDE.md from cwd up to git root.
        Agent::Droid => layered(
            start,
            home,
            &[&[".factory", "AGENTS.md"]],
            &[&["AGENTS.md"], &["CLAUDE.md"]],
        ),

        // Binary 1.18.16: project `AGENTS.md` / `CLAUDE.md` / `CONTEXT.md`,
        // plus `~/.claude/CLAUDE.md` as long as `disableClaudeCodePrompt` is
        // false (default). No global location of its own.
        Agent::OpenCode => layered(
            start,
            home,
            &[&[".claude", "CLAUDE.md"]],
            &[&["AGENTS.md"], &["CLAUDE.md"], &["opencode.md"]],
        ),

        // Pi reads AGENTS.md (home + project cascade) — the same channel the
        // tokenade scaffold writes into. Project-local `.pi/` resources are
        // trust-gated and not part of the bloat-prone rules cascade.
        // Shipped README: `~/.pi/agent/AGENTS.md` (global), not `~/AGENTS.md`.
        Agent::Pi => layered(
            start,
            home,
            &[&[".pi", "agent", "AGENTS.md"]],
            &[&["AGENTS.md"], &["CLAUDE.md"]],
        ),

        Agent::KiloCode => layered(start, None, &[], &[&[".kilocoderules"]]),

        Agent::Aider => layered(
            start,
            home,
            &[&[".aider.conf.yml"]],
            &[&["CONVENTIONS.md"], &[".aider.conf.yml"]],
        ),

        // Shipped skill: first match wins. `.hermes.md`/`HERMES.md` walks
        // up to the git root; `AGENTS.md`/`CLAUDE.md` cwd only.
        // `SOUL.md` in `$HERMES_HOME` is the identity, not the rules.
        // No `~/.hermes/rules.md`.
        Agent::Hermes => layered(
            start,
            home,
            &[&[".hermes", "SOUL.md"]],
            &[&[".hermes.md"], &["HERMES.md"], &["AGENTS.md"]],
        ),

        // Qwen Code mirrors Gemini CLI's cascade under ~/.qwen/ + QWEN.md.
        Agent::Qwen => layered(start, home, &[&[".qwen", "QWEN.md"]], &[&["QWEN.md"]]),

        // User-guide 12-project-rules.md (Grok 1.0.41): `$GROK_HOME/rules/*.md`
        // (not a `rules.md` file), plus named files (AGENTS.md, CLAUDE.md, …)
        // and, compat on, `~/.claude/` + `~/.cursor/rules/*.md`.
        Agent::Grok => layered(
            start,
            home,
            &[
                &[".grok", "rules", "tokenade.md"],
                &[".claude", "CLAUDE.md"],
                &[".claude", "AGENTS.md"],
                &[".cursor", "rules", "tokenade.md"],
            ],
            &[&["AGENTS.md"], &["CLAUDE.md"], &[".grokrules"]],
        ),

        Agent::OpenClaw | Agent::Antigravity => cascade_paths(start, home),

        // Odysseus has no formal rules cascade. The proposed convention is
        // `data/soul.md` relative to the workspace root — check for it only;
        // fall back to empty (no CLAUDE.md-style inheritance).
        Agent::Odysseus => vec![start.join("data").join("soul.md")],
    }
}

/// One agent's rules cascade: each `home_files` entry joined under `home`
/// (when known), then, for every ancestor of `start` (nearest first), each
/// `dir_files` entry joined under it. First occurrence of a path wins.
#[cfg(test)]
fn layered(
    start: &Path,
    home: Option<&Path>,
    home_files: &[&[&str]],
    dir_files: &[&[&str]],
) -> Vec<PathBuf> {
    let join =
        |base: &Path, parts: &[&str]| parts.iter().fold(base.to_path_buf(), |p, s| p.join(s));
    let homes = home
        .into_iter()
        .flat_map(|h| home_files.iter().map(move |f| join(h, f)));
    let dirs = start
        .ancestors()
        .flat_map(|d| dir_files.iter().map(move |f| join(d, f)));
    let mut out = Vec::new();
    for p in homes.chain(dirs) {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Read the existing members of a cascade from disk, returning each as
/// `(display_path, content)` in load order. Silently skips files that do
/// not exist or cannot be read.
pub fn read_cascade(start: &Path, home: Option<&Path>) -> Vec<(String, String)> {
    existing_cascade(start, home)
        .into_iter()
        .map(|(p, c)| (p.display().to_string(), c))
        .collect()
}

/// The existing cascade members, ONE entry per file on disk (#9).
///
/// Two spellings can name one file: `$CLAUDE_CONFIG_DIR/CLAUDE.md` symlinked
/// to `~/.claude/CLAUDE.md` (also reached as the home ancestor's
/// `.claude/CLAUDE.md`), a dotfile repo checkout, a symlinked project dir.
/// Kept as two entries, dedup compared the file with itself, found every line
/// "duplicated" and stripped it from one spelling — that is, from the file.
/// Identity is the canonical path; the LAST spelling (most-specific load
/// position) is the one kept.
pub(crate) fn existing_cascade(start: &Path, home: Option<&Path>) -> Vec<(PathBuf, String)> {
    let mut out: Vec<(PathBuf, PathBuf, String)> = Vec::new();
    for p in cascade_paths(start, home) {
        let Ok(c) = std::fs::read_to_string(&p) else {
            continue;
        };
        let id = p.canonicalize().unwrap_or_else(|_| p.clone());
        out.retain(|(seen, _, _)| *seen != id);
        out.push((id, p, c));
    }
    out.into_iter().map(|(_, p, c)| (p, c)).collect()
}
