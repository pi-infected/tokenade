//! **One function per hook installed in Claude Code.**
//!
//! Index, post-read, post-fetch, pre-edit, and the main hook. They look alike
//! and are NOT interchangeable: each has its own matcher, and an over-broad
//! matcher intercepts a tool we cannot do anything with — which costs a
//! round-trip per call without folding anything.

use super::*;

/// One hook entry Tokenade keeps in Claude Code's settings: the event it
/// hangs on, the tools it matches, its tag and the dispatch verb it runs.
struct HookSpec {
    event: &'static str,
    matcher: &'static str,
    tag: &'static str,
    subcmd: &'static str,
}

/// Put `spec` in the loaded `settings` (added, kept, or healed in place — see
/// `upsert_tokenade_hook`) and write the file through `write` unless this is a
/// dry run. Each installer keeps only what is its own: how it opens the file,
/// its matcher and the reason for it, and anything it does after.
fn apply_hook_spec(
    path: PathBuf,
    mut settings: serde_json::Value,
    spec: &HookSpec,
    exe: &str,
    debug_log_path: Option<&str>,
    dry_run: bool,
    write: impl FnOnce(&Path, &str) -> Result<(), String>,
) -> HookOutcome {
    let hooks = claude_hooks_object(&mut settings, debug_log_path);
    let array = ensure_array_entry(hooks, spec.event);
    let command = build_hook_command(exe, spec.subcmd, debug_log_path);
    let up = upsert_tokenade_hook(array, spec.tag, spec.subcmd, Some(spec.matcher), &command);
    if up == HookUpsert::Present {
        return HookOutcome::AlreadyPresent;
    }
    let outcome = if up == HookUpsert::Refreshed {
        HookOutcome::Refreshed(path.clone())
    } else {
        HookOutcome::Installed(path.clone())
    };
    if dry_run {
        return outcome;
    }
    let content = serde_json::to_string_pretty(&settings).unwrap();
    match write(&path, &content) {
        Ok(()) => outcome,
        Err(e) => HookOutcome::Failed(format!("write {}: {e}", path.display())),
    }
}

const INDEX_HOOK: HookSpec = HookSpec {
    event: "PostToolUse",
    // #561/#562 — content-aware idempotency (same as install_claude_code_hook).
    matcher: "Edit|Write|MultiEdit",
    tag: "tokenade-index",
    subcmd: "index-touch",
};

const POSTWEBFETCH_HOOK: HookSpec = HookSpec {
    event: "PostToolUse",
    matcher: "WebFetch",
    tag: "tokenade-postwebfetch",
    subcmd: "hookwrap-postwebfetch",
};

const PRE_EDIT_HOOK: HookSpec = HookSpec {
    event: "PreToolUse",
    matcher: "Edit|Write|MultiEdit",
    tag: "tokenade-pre-edit",
    subcmd: "pre-edit-snapshot",
};

/// The installers that need nothing of their own: open the settings, apply
/// their spec, write if changed. Each stays a named function (install_cli
/// hands them out as `ClaudeHook` pointers).
fn install_spec_hook(
    spec: &HookSpec,
    root: &Path,
    exe: &str,
    debug_log_path: Option<&str>,
    global: bool,
    home: Option<&Path>,
    dry_run: bool,
) -> HookOutcome {
    let (path, settings) = match open_claude_settings(root, global, home, dry_run) {
        Ok(v) => v,
        Err(o) => return o,
    };
    apply_hook_spec(
        path,
        settings,
        spec,
        exe,
        debug_log_path,
        dry_run,
        write_if_changed,
    )
}

/// The write every installer but the main one uses: identical bytes are a
/// silent no-op, so re-running `tokenade install` neither churns timestamps nor
/// re-prompts the agent's settings watcher.
fn write_if_changed(path: &Path, content: &str) -> Result<(), String> {
    idempotent_write(path, content)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub(crate) fn install_claude_code_index_hook(
    root: &Path,
    exe: &str,
    debug_log_path: Option<&str>,
    global: bool,
    home: Option<&Path>,
    dry_run: bool,
) -> HookOutcome {
    install_spec_hook(
        &INDEX_HOOK,
        root,
        exe,
        debug_log_path,
        global,
        home,
        dry_run,
    )
}

/// Install the PostToolUse `Read` hook (`hookwrap-postread`) that
/// delivers staged Read compactions as `additionalContext` — the
/// second half of the allow+updatedInput Read flow (see
/// `emit_read_compaction`). Tagged `tokenade-postread` for clean
/// uninstall.
///
/// On success with `global: true` (and not dry-run) this drops the
/// `~/.tokenade/postread-hook-ok` marker the PreToolUse side checks
/// before switching away from the legacy deny flow. The marker is
/// deliberately NOT written for per-project installs: the PreToolUse
/// hook can fire in ANY project, and staged context must never be
/// emitted where no postread hook will deliver it.
pub(crate) fn install_claude_code_postread_hook(
    root: &Path,
    exe: &str,
    debug_log_path: Option<&str>,
    global: bool,
    home: Option<&Path>,
    dry_run: bool,
) -> HookOutcome {
    // #556 — TOKENADE_NO_HOOK opt-out (see install_claude_code_hook).
    if is_hook_opted_out() {
        return HookOutcome::OptedOut;
    }
    let Some(path) = hook_settings_path(root, global, home) else {
        return HookOutcome::Failed("no home dir resolved for global install".into());
    };
    let finish = |outcome: HookOutcome| {
        let hook_live = matches!(
            outcome,
            HookOutcome::Installed(_) | HookOutcome::Refreshed(_) | HookOutcome::AlreadyPresent
        );
        if hook_live && global && !dry_run {
            let marker = postread_marker_path();
            if let Some(parent) = marker.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&marker, env!("CARGO_PKG_VERSION"));
        }
        outcome
    };
    if !dry_run {
        if let Some(parent) = path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                return HookOutcome::Failed(format!("mkdir {}: {e}", parent.display()));
            }
        }
    }
    let settings: serde_json::Value = match super::json_util::read_json_object_or_bail(&path) {
        Ok(v) => v,
        Err(e) => return HookOutcome::Failed(e),
    };
    finish(apply_hook_spec(
        path,
        settings,
        &HookSpec {
            event: "PostToolUse",
            // #561/#562 — content-aware idempotency (same as install_claude_code_hook).
            // Grep joins Read: both stage a compacted view at PreToolUse that this
            // hook delivers as additionalContext. Glob joins them for a different
            // reason — it needs no staging, it rewrites its own result in place via
            // `updatedToolOutput` (see `handle_glob_posttool`). Changing this string
            // makes an existing install REFRESH itself on the next `tokenade
            // install`, which is how the matcher migrates without a bespoke
            // migration.
            matcher: "Read|Grep|Glob",
            tag: "tokenade-postread",
            subcmd: "hookwrap-postread",
        },
        exe,
        debug_log_path,
        dry_run,
        write_if_changed,
    ))
}

/// #955 v2 (case 3) — install the PostToolUse `WebFetch` failure net
/// (`hookwrap-postwebfetch`): when the NATIVE WebFetch ran (selective
/// mode passthrough) and its result looks like a fetch failure
/// (403/bot-block/timeout/near-empty), a one-line `additionalContext`
/// hint points the agent at `tokenade web <url>` (browser-profile
/// fetch). Tagged `tokenade-postwebfetch` for clean uninstall.
pub(crate) fn install_claude_code_postwebfetch_hook(
    root: &Path,
    exe: &str,
    debug_log_path: Option<&str>,
    global: bool,
    home: Option<&Path>,
    dry_run: bool,
) -> HookOutcome {
    install_spec_hook(
        &POSTWEBFETCH_HOOK,
        root,
        exe,
        debug_log_path,
        global,
        home,
        dry_run,
    )
}

/// Install a PreToolUse hook that fires BEFORE Edit/Write/MultiEdit to
/// snapshot the file into dedup_ref. This enables `file_diff` hints even
/// when the agent never Read the file prior to editing.
/// Tagged `tokenade-pre-edit` for clean uninstall.
pub(crate) fn install_claude_code_pre_edit_hook(
    root: &Path,
    exe: &str,
    debug_log_path: Option<&str>,
    global: bool,
    home: Option<&Path>,
    dry_run: bool,
) -> HookOutcome {
    install_spec_hook(
        &PRE_EDIT_HOOK,
        root,
        exe,
        debug_log_path,
        global,
        home,
        dry_run,
    )
}

pub(crate) fn install_claude_code_hook(
    root: &Path,
    exe: &str,
    debug_log_path: Option<&str>,
    global: bool,
    home: Option<&Path>,
    dry_run: bool,
) -> HookOutcome {
    // #556 — TOKENADE_NO_HOOK opt-out moved INTO the installer (was a
    // caller-side gate that didn't cover every installer — the LSP
    // enforcement hook ignored it). Returning OptedOut makes the
    // HookOutcome variant honest at the type level.
    if is_hook_opted_out() {
        return HookOutcome::OptedOut;
    }
    let Some(path) = hook_settings_path(root, global, home) else {
        return HookOutcome::Failed("no home dir resolved for global install".into());
    };
    if !dry_run {
        if let Some(parent) = path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                return HookOutcome::Failed(format!("mkdir {}: {e}", parent.display()));
            }
        }
    }
    // Defensive backup: if an existing settings.json is present, snapshot
    // it before we mutate. `backup_file` dedups (no copy when identical to
    // the newest existing backup) and caps retention, so the ~6h self-heal
    // re-running doesn't pile up hundreds of copies. Skipped silently if
    // there's no existing file (nothing to lose) AND in dry-run (no mutation).
    if !dry_run && path.exists() {
        crate::diagnostics_cli::backup_file(&path);
    }
    let settings: serde_json::Value = match super::json_util::read_json_object_or_bail(&path) {
        Ok(v) => v,
        Err(e) => return HookOutcome::Failed(e),
    };
    apply_hook_spec(
        path,
        settings,
        &HookSpec {
            event: "PostToolUse",
            // #561/#562 — the canonical entry the install path WANTS: an
            // existing `tokenade`-tagged entry that matches stays
            // (AlreadyPresent), one that drifted is replaced (Refreshed).
            // Matcher is `Bash|Read`: `cmd_hookwrap` handles Bash (gain log +
            // search-tool hint) and Read (the skeleton/auto read-hint via
            // `handle_read_posttool`). The 2026-06 pivot narrowed this to
            // `Bash`, which silently disabled the read-hint even though its
            // handler stayed live — restored here. (Read also has the separate
            // `hookwrap-postread` hook for staged-content delivery; both firing
            // is fine — the read-hint bails when the result already carries a
            // `§ref:` marker, so they don't double up.)
            matcher: "Bash|Read",
            tag: "tokenade",
            subcmd: "hookwrap",
        },
        exe,
        debug_log_path,
        dry_run,
        // The main hook writes atomically, after the backup taken above.
        |p, c| write_json_atomic(p, c).map_err(|e| e.to_string()),
    )
}
