//! Rules-file scaffold for AI coding agents.
//!
//! The CLI lecture (`tokenade map`, wrap, exec, « Keep output lean ») lives
//! in each agent's **machine-global** rules file. Project files carry a
//! pointer so a clone does not re-tax every session, and so two files in
//! the same directory cannot stack the same ~1 200 tokens.
//!
//! Agents with no global address (Aider, Odysseus, …) keep the
//! lecture in the project file they actually read.
//!
//! Hook-first since the 2026-06 pivot: the MCP server is no longer
//! installed by default, so the scaffold nudges CLI commands, not
//! `mcp__tokenade__*` tools.
//!
//! Invoked from TWO entry points:
//!   1. **SessionStart / MCP `initialize` handler** — auto-runs on the
//!      first session in any project where tokenade is wired in.
//!   2. **CLI** `tokenade install` — seeds the files up front.
//!
//! Idempotent. Non-destructive. Detects which agents the user has
//! installed (via `~/.<agent>/` presence) and only scaffolds files
//! for those agents.

use std::path::{Path, PathBuf};

/// HTML comment marker that bounds our scaffold block in any rules
/// file. Lets us detect "already appended" on subsequent runs.
pub const SCAFFOLD_MARKER: &str = "<!-- tokenade-scaffold -->";

/// Rules files written for EVERY project regardless of detected
/// agents. `CLAUDE.md` for Claude Code, `AGENTS.md` for the
/// cross-agent standard (Cursor ≥2025-12, Codex, Zed, Continue).
const PRIMARY_AGENT_FILES: &[&str] = &["CLAUDE.md", "AGENTS.md"];

/// Project files a specific agent reads, which keep the whole lesson as long
/// as one of their PRESENT readers has no global. Empty list: we do not know
/// who reads them (Roo, legacy files) — the lesson stays.
///
/// `.github/copilot-instructions.md` stayed complete in every case, for
/// Copilot VS Code; Copilot CLI ALSO loads it, next to its global
/// `~/.copilot/copilot-instructions.md` — captured ×2 on 2026-09-28 on a
/// machine without VS Code.
///
/// Hermes loads `.hermes.md` / `HERMES.md` (first match, parents up to the
/// git root) — not `.hermes_rules.md`.
fn dedicated_project_file_readers(target: &Path) -> Option<&'static [crate::detect::Agent]> {
    use crate::detect::Agent::*;
    let name = target.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let readers: &'static [crate::detect::Agent] = match name {
        "copilot-instructions.md" => &[Copilot, CopilotVsCode],
        ".hermes.md" | "HERMES.md" | "soul.md" => &[Hermes],
        "opencode.md" => &[OpenCode],
        ".kilocoderules" => &[KiloCode],
        // Devin Desktop (`localRulesFilePathSegments: [".windsurfrules"]`).
        ".windsurfrules" => &[DevinDesktop],
        _ if target
            .components()
            .any(|c| c.as_os_str() == ".roo" || c.as_os_str() == ".kilocode") =>
        {
            &[]
        }
        _ => return None,
    };
    Some(readers)
}

/// The pointer written in place of the block, inside the same markers — they
/// are how update and uninstall find it again.
/// The pointer 1.1.18–1.1.19 wrote; the tests treat it as a leftover to heal.
#[cfg(test)]
pub(crate) fn pointer_block() -> String {
    format!(
        "{SCAFFOLD_MARKER}\n## Project rules\n\
         The `tokenade` CLI is available globally. Its usage rules are loaded \
         from this machine's agent config — if the Tokenade instruction is \
         already in the context, do not open another copy.\n\
         {SCAFFOLD_END_MARKER}"
    )
}

/// Scaffold content version. Bumped whenever [`scaffold_block`]'s
/// text changes in a way users should see (new rule, removed rule,
/// reworded guidance). Stored in `.tokenade/scaffold.flag` so
/// projects that were scaffolded under an older version trigger the
/// in-place upgrade path the next time `ensure()` runs — `tokenade
/// install` and the SessionStart hook. It said "the next `tokenade mcp`
/// session boot" until 2026-08-25, naming the MCP-server entry point the
/// product dropped at the zero-MCP pivot: a version bump would have read
/// as reaching users it could no longer reach.
// Bumped 4 → 5 (#449): scaffold_block() removed the
// `claude_memory_recall` line when that MCP tool was retired, but the
// version stayed at 4 so the in-place upgrade never fired on existing
// repos. Bumping forces every repo's next install / SessionStart to
// splice the new rules block over the stale one.
// Bumped 5 → 6 (#529): some projects scaffolded under the pre-marker
// era still carry legacy un-wrapped prose (`## Codebase exploration`
// + `## Engineering principles`) ABOVE the modern marker block, so
// every session loads the same rules twice. `write_scaffold_to` now
// detects and strips that legacy fingerprint; the version bump is
// what makes the cleanup actually fire on existing repos.
// Bumped 8 → 9 (P8, 2026-06): rules block reworded to v4 — bypass
// guidance inverted (the hook now auto-passes interactive TTY
// commands through, so agents must NOT pre-emptively prefix
// TOKENADE_HOOK_DISABLED "just in case"; bypasses are also measured
// as lost savings now), plus web-tool guidance (serp_compact /
// web_html_to_markdown were near-unused: 0.3% of calls).
// Bumped 9 → 10 (2026-06): added the "batch independent work into one turn"
// rule (read_many / run_batch / parallel tool calls) + "don't re-Read a file
// already read this session" — turn count drives cost (cache re-read every
// turn), the biggest lever; see THOL input-token breakdown.
// Bumped 11 → 12 (2026-06 pivot): hook-first. The MCP server is no longer
// scaffolded by default (bench: MCP manifest is a net parasite at ctc=0; a
// minimal CLI nudge beats a proactive multi-rule block). scaffold_block()
// collapsed to a single bare CLI exploration nudge — no `mcp__tokenade__*`,
// no proactive multi-rule prose (a verbose proactive nudge measured WORSE
// than hook-only). Bumping forces existing repos to splice over the v4 block.
// Bumped 12 → 13: add ONE line advertising `tokenade exec` (think-in-code).
// The think-in-code sandbox survived the MCP retirement as a CLI command
// (`tokenade exec`), but nothing told the agent it exists — the only lever
// that has to be INVOKED rather than firing passively, and historically the
// single biggest saver (it keeps large intermediate data out of context).
// One terse clause, not a proactive block, so we don't regress the
// verbose-nudge-is-worse finding.
// Bumped 13 → 14 (2026-06 #1072): the code-intel CLIs (skeleton/query/
// impact) are now variadic — advertise `<file…>`/`<symbol…>` so the
// agent passes MULTIPLE targets in ONE invocation instead of one per
// turn. Turn count drives cost (full conversation re-read from cache
// every turn); batching N lookups into 1 turn is the same lever as
// read_many/run_batch. The bench showed an agent chaining `tokenade
// map; tokenade skeleton x; tokenade query y` across N sequential
// turns and losing to a control that batched — this closes that gap.
// Still one terse clause, not a proactive block (verbose-nudge-worse).
// Bumped 14 → 15 (2026-06 regression fix): restore the bulk-edit clause
// for `tokenade exec`. The v14 scaffold only advertised exec for
// "filtering or aggregating a large output" (reading data) — it dropped
// the "mechanical edit across many files → ONE script, not Read+Edit
// per file" lever that historically drove code-migration −52% (control
// derails 42 turns → tokenade 8). That clause lived in the retired
// tokenade-mcp MCP_INSTRUCTIONS and was never ported to the scaffold,
// the only channel that still reaches Claude Code (hooks-only). Keeps
// the Read-before-Edit guard so we don't reopen the "don't pre-inspect"
// cascade regression. Still one terse clause.
// Bumped 15 → 16 (2026-06): extend the `tokenade exec` clause to cover
// READ-side fan-out, not just edits — answering several questions about
// the same data, or pulling facts from several files, in ONE script
// instead of one awk/grep/Read per question. The bench showed an agent
// running 4 separate awk passes over one big file (data-bigvolume) and
// 4 sequential Reads to extract from several files (html-extract),
// paying a turn each, when one exec script would do it in one. Still one
// terse clause appended to the existing exec sentence (verbose-worse).
// Bumped 16 → 17 (2026-06 #1072): forceful scaffold batching rule (see
// commit 7e928811) + reactive per-session Read nudge.
// Bumped 17 → 18 (2026-06 regression fix): scope the exploration CLIs.
// The block led with `map`/`skeleton`/`query`/`semantic`, nudging the
// agent to explore even when the task already named a file. rep=1 bench:
// code-debug-cilog +112% (agent ran `tokenade map`+`find`+`Read AGENTS.md`
// on a one-file "read build.log" task before answering), doc-digest +10%
// and code-overview-cobra indirection followed the same shape. Prepend one
// terse scoping sentence: exploration CLIs are for when you DON'T know
// where code lives; a named file or known path → open it directly, no
// `map`/`semantic`/`skeleton` round-trip first. Complements the existing
// "to read/digest one file use Read directly" clause. Still one clause,
// not a proactive block (verbose-nudge-worse holds).
// Bumped 18 → 19 (2026-06): simplify the wording. Same levers (scoping,
// the CLI list, variadic batching, exec for filter/multi-question/
// bulk-edit, the Read-before-Edit guard, "use Read for one file") but
// stripped of redundant qualifiers and run-on phrasing — ~250 → ~150
// tokens. The scaffold is a fixed per-session tax (CLAUDE.md is loaded
// every session, and re-injected via additionalContext the session it's
// written), so a clearer, shorter block both reads better and shrinks
// the tax. Bumping forces existing repos to splice over the v18 block.
// Bumped 21 → 22 (2026-06): add a "## Commands" clause telling hookless
// agents to wrap their commands with `tokenade wrap`. tokenade's auto-
// compaction is hook-only, and only TWO agents expose a usable hook —
// Claude Code and Gemini CLI; every other agent (Codex, Cursor, Copilot,
// Aider, Claude Desktop, a bare shell) got ZERO Bash compaction. The clause
// used to be gated by agent NAME ("if you are not Claude Code or Gemini CLI"),
// which was true when written and false by 2026-08-08: NINE agents carry hooks
// (`coverage()` == `Hook`), so seven of them read "you have no hooks, wrap
// every command by hand" — a stale-roster defect in the surface every agent reads.
// A hardcoded roster in prose rots; the clause now points at `tokenade detect`,
// which answers for the agent actually running. Also splits the old
// `exec` paragraph into a "## Read or edit several files: one turn, not N"
// lever (parallel tool calls — the top batchable opportunity sequence
// mining found, previously taught only by a reactive hook) and a
// recentred "## Compute over data with `tokenade exec`" (exec is compute,
// not a file reader). Bumping forces existing repos to splice over v21.
// Refined (post-bench): the "edit several files in parallel" lever and the
// "one mechanical edit → ONE script" lever gave OPPOSITE advice for a
// migration. A bench run took the parallel-Write-all-12-files path (55.6k
// output tokens vs ~3.9k for the script path — 14×). Added an explicit
// exception so the parallel-edit rule defers to the script for the SAME
// mechanical change across many files.
// Bumped 22 → 23 (2026-06): the "## Commands" clause now tells hookless
// Windows agents whose commands are PowerShell/cmd (not bash) to add
// `--shell powershell` / `--shell cmd` so `tokenade wrap` runs them under
// the right interpreter instead of bash.
// Bumped 23 → 24 (2026-06, bench fix): the v22 "Read OR EDIT several files
// in parallel" lever BACKFIRED on migrations — the agent read+edited all 12
// files one-by-one (13 Read + 12 Edit, huge output) instead of one sed
// script, so code-migration-py went +7.7% → +116% vs control (reps=3).
// Scoping it to reads-only only HALVED it (+60%): the eager-read itself was
// the trap (read-all-up-front → edit-all).
// Bumped 24 → 25 (2026-06, bench fix): REMOVED the whole "## Read several
// files: one turn, not N" section. The static prompt telling the agent to
// mass-read/mass-edit was the culprit; deleting it lets the agent fall into
// the cheaper one-script path on migrations like control does. The
// migration→script guidance stays in the exec section. The REACTIVE hook
// nudge (batching_read_nudge) is KEPT — it's the static section that
// backfired, not the hook.
// Bumped 40 → 41 (2026-08-04, accuracy): the exec section said the script
// "runs in a sandbox". `sandbox.rs`'s own module doc is honest that it is not
// one — "the OS-level process boundary + resource caps + env scrubbing, not a
// real syscall jail […] treat scripts as if your shell ran them" — and a probe
// confirmed it: a script wrote outside the cwd and read `$HOME` freely. The
// caps and the env scrubbing ARE real (12 env vars reach the child). Only the
// word "sandbox" was wrong, and it is the one word an agent would lean on when
// deciding whether some script is safe to run. The bump is what makes the
// correction reach projects that already have a scaffolded CLAUDE.md; without
// it the fix would only ever land on new ones.
// Bumped 43 → 44: the `exec` language list is now DERIVED from
// `sandbox::LANGS` instead of frozen in the sentence — it had lost `bash`.
// Same reasoning as the bump below: without it, only new projects get the fix.
// Bumped 42 → 43: the "Commands" clause named Claude Code and Gemini CLI
// as the only hooked agents. Nine carry hooks today, so seven were told to wrap
// by hand what their hook already folds. Without this bump the corrected text
// reaches new projects only — every already-scaffolded project keeps the wrong
// sentence, which is the "a fix that never reaches the installations" class.
// Bumped 49 → 50: co-loaded files (`CLAUDE.md`, `.cursorrules`, `.grokrules`)
// that already hold a full rules block must splice to `pointer_block()`. The
// flag skip hid them — `scaffold_block()` text is unchanged; the on-disk
// *shape* of co-loaded files is what moves.
// Bumped 50 → 51: the CLI lecture moves to each agent's machine-global
// rules file. Project files splice to `pointer_block()` when that agent
// has a global address; `ensure_global_rules` runs from `ensure` and
// from the post-upgrade refresh so existing installs migrate.
// Bumped 51 → 52: a global write with no `<!-- tokenade-scaffold -->`
// used to APPEND. The unmarked healer now recognises Searching /
// Reading / Fetching, and each global is rendered for the agent that
// *reads* the file (not who launched tokenade).
// Bumped 52 → 53: unmarked healer also drops a truncated
// `## Keep output lean` / « Keep prose terse. » stub left outside the
// marker, and a duplicate `## Project rules` heading (including
// leftover `~/CLAUDE.md`).
// Bumped 53 → 54: nested crate `CLAUDE.md` / `AGENTS.md` splice to
// pointers on CLI start (`heal_project_lectures`), and a
// `<!-- tokenade:start -->` fence without end marker is stripped.
// Bumped 54 → 55: upgrade wipes every Tokenade-owned region (markers,
// old fence, our H2 titles) then writes the current block. Bodies are
// not fingerprinted — covering every prior wording was the class of bug.
// Bumped 55 → 56: no more pointer. A project file carries the complete
// lesson (a present reader has no global) or nothing — our block removed,
// the file deleted if only we remained. OpenCode, Copilot CLI and Kilo
// have a global.
// Bumped 58 → 59: paragraphs outside the markers that repeat a lesson line
// for line are dropped (`drop_echoed_lesson`) — copies left by pre-2.0.4
// upgrades, kept forever by markers-only matching.
pub const SCAFFOLD_VERSION: u32 = 59;

/// Short 1.1.18 fence. The lesson now lives in the same file.
pub(crate) const OLD_CLAUDE_FENCE_START: &str = "<!-- tokenade:start -->";
pub(crate) const OLD_CLAUDE_FENCE_END: &str = "<!-- tokenade:end -->";

mod gitignore;
mod global;
mod housekeeping;
mod lesson;
mod observed;
mod targets;
mod write;
pub use gitignore::*;
pub use global::*;
pub use housekeeping::*;
pub use lesson::*;
pub use observed::*;
pub use targets::*;
pub(crate) use write::SCAFFOLD_END_MARKER;
use write::*;

/// Result of `ensure`: which files were touched, for telemetry.
#[derive(Debug, Default)]
pub struct ScaffoldResult {
    pub files_written: Vec<String>,
    pub skipped: bool,
}

/// Marker file recording that this project's scaffold blocks were RETRACTED
/// because the machine hit its quota. Its presence means "restore me once
/// the quota is back"; `ensure()` refuses to (re)write scaffold while the
/// machine is gated, so an UPGRADE (SCAFFOLD_VERSION bump, npm postinstall)
/// can never sneak the rules back into a paused machine's projects.
fn retracted_marker(root: &Path) -> PathBuf {
    root.join(".tokenade").join("scaffold.retracted")
}

/// Remove the tokenade rules block (marker → end-marker) from every rules
/// file of this project. User content is never touched — only our marked
/// block is spliced out; unreadable/absent files are skipped. Returns the
/// files actually modified.
pub fn retract(root: &Path) -> Vec<String> {
    let mut candidates: Vec<PathBuf> = PRIMARY_AGENT_FILES.iter().map(|n| root.join(n)).collect();
    candidates.extend(detect_installed_agents(root));
    candidates.extend(AGENT_PROJECT_FILES.iter().map(|n| root.join(n)));
    candidates.extend(leftover_project_files(root));
    let mut touched = Vec::new();
    for path in candidates {
        let Ok(existing) = std::fs::read_to_string(&path) else {
            continue;
        };
        // `None` also for merge-mangled markers (end before start) — leave
        // alone, same guard as the write path.
        let Some(out) = global::without_marked_block(&existing) else {
            continue;
        };
        if crate::paths::write_atomic_repo_scoped(root, &path, &out).is_ok() {
            touched.push(
                path.strip_prefix(root)
                    .unwrap_or(&path)
                    .display()
                    .to_string(),
            );
        }
    }
    touched
}

/// Keep the on-disk scaffold in step with the quota gate — the PO contract
/// (2026-07-13): past the limit, the NEXT tokenade invocation removes every
/// tokenade prompt from the project's rules files; once quota is back, the
/// next invocation restores them. Wired into `compaction_gate()` so it fires
/// on EVERY channel — all agents (the rules files come from
/// `detect_installed_agents`), all shells (PATH shim / PowerShell / cmd route
/// through the same chokepoint), all OSes (plain fs ops). State lives in
/// `.tokenade/scaffold.retracted` (a JSON list of the files we actually
/// stripped) so both directions are one `stat` when nothing changed, and the
/// restore is SURGICAL: only the files we retracted get their block back —
/// running gated in a non-project dir never seeds a new scaffold on recovery.
/// Returns what happened, if anything ("retracted"/"restored").
pub fn sync_gate_state(root: &Path, gated: bool) -> Option<&'static str> {
    let marker = retracted_marker(root);
    match (gated, marker.exists()) {
        (true, false) => {
            let touched = retract(root);
            if touched.is_empty() {
                // Nothing of ours here (not a scaffolded project) — no state
                // to record, nothing to restore later.
                return None;
            }
            crate::platform::ensure_parent_dir(&marker);
            // `.tokenade/` sits inside the repo too — a clone can ship it
            // pre-populated with symlinks. Same guard, same reason.
            let _ = crate::paths::write_atomic_repo_scoped(
                root,
                &marker,
                &serde_json::to_string(&touched).unwrap_or_else(|_| "[]".into()),
            );
            crate::debug_log::log(
                "project-scaffold",
                "gate_retracted",
                serde_json::json!({ "files": touched }),
            );
            Some("retracted")
        }
        (false, true) => {
            let files: Vec<String> = std::fs::read_to_string(&marker)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            // Remove the marker FIRST: ensure()/write_scaffold_to are guarded
            // on it, and a half-restored project self-heals on the next call.
            let _ = std::fs::remove_file(&marker);
            let mut restored = Vec::new();
            for rel in &files {
                let p = root.join(rel);
                let note = p.file_name().and_then(|n| n.to_str()) != Some("CLAUDE.md");
                if write_scaffold_to(root, &p, note) == Some(true) {
                    restored.push(rel.clone());
                }
            }
            crate::debug_log::log(
                "project-scaffold",
                "gate_restored",
                serde_json::json!({ "files": restored }),
            );
            Some("restored")
        }
        _ => None,
    }
}

#[cfg(test)]
include!("project_scaffold_tests.rs");
