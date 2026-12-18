//! **May a hook say « already in your context »?** Not while a recent
//! compaction voided that context, nor while a subagent (a sidechain sharing
//! the session id but not its context) runs. Every substitution path — read
//! dedup, diffs, replay, the `wrap` range reads — asks these two gates first.
//! Split out of `read_pretool.rs`, which they had outgrown: half their callers
//! are not the Read hook.

use super::*;

/// The session id as the state files name it: alphanumerics only, 40 at most.
fn session_key(session_id: &str) -> String {
    session_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(40)
        .collect()
}

/// CLASS-1 unified gate: TRUE when "already in your context" claims are
/// unverifiable — a sidechain shares session_id but not context, and a
/// recent compaction voided whatever WAS there (audit V1: the whole
/// read-dedup family trusted a 900s wall-clock proxy while only replay
/// read the PreCompact marker). While true, every substitution phase
/// degrades to a full serve.
///
/// This is the compaction-recency HALF of that gate; `sidechain_window_active`
/// is the other. Still required even same-context — a PreCompact voids what the
/// model saw.
///
/// **The window MUST stay the one the dedup claim uses.** Both read
/// `read_context_recency_secs()`, and that is not a coincidence to be tidied
/// away — it is what makes the gate airtight rather than merely helpful:
///
/// * a claim is only made for a read YOUNGER than W (`range_is_covered` takes
///   the same W);
/// * a compaction in the last W silences every claim.
///
/// So a read that predates a compaction can never be claimed. Either the
/// compaction is recent and the gate fires, or the compaction is older than W —
/// in which case the read that preceded it is older still, and is not claimable
/// on age alone. Give the two paths different windows and the hole opens
/// silently in the gap between them: the model would be told a file is "still in
/// your context" after a compaction dropped it, and would be reasoning about
/// content it cannot see.
///
/// `token-optimizer` shipped exactly that bug and fixed it by CLEARING the
/// session's read rows at compaction (`fix(#101): clear live-session read cache
/// after compaction`). Their `--clear` hit an `all` branch that never touched
/// the live session. tokenade needs no clear because of the shared window —
/// which is only true while it stays shared.
pub(crate) fn compaction_recent(session_id: &str) -> bool {
    if session_id.is_empty() {
        return false;
    }
    let skey = session_key(session_id);
    let recency = read_context_recency_secs();
    if recency == 0 {
        return false;
    }
    let Ok(md) = std::fs::metadata(super::replay::compact_ts_path(&skey)) else {
        return false;
    };
    md.modified()
        .ok()
        .and_then(|m| std::time::SystemTime::now().duration_since(m).ok())
        .map(|age| age.as_secs() < recency)
        .unwrap_or(false)
}

/// TRUE while a subagent was spawned recently in this session: sidechains
/// share session_id but not context, so "already in your context" claims
/// are unverifiable — substitution paths must degrade to full serves.
pub(crate) fn sidechain_window_active(session_id: &str) -> bool {
    if session_id.is_empty() {
        return false;
    }
    let skey = session_key(session_id);
    let p = super::read_staging::read_pending_dir().join(format!("sidechain-{skey}"));
    let (count, ts) = super::read_sidechain_state(&p);
    if count == 0 {
        return false;
    }
    // Exact window: SubagentStop decrements to zero the moment the last
    // subagent finishes. The 15-min TTL remains ONLY as a crash-safety net
    // (a killed subagent that never emitted SubagentStop must not suspend
    // claims forever).
    let now = tokenade_core::platform::now_unix_secs();
    now.saturating_sub(ts) < 900
}
