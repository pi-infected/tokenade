//! The tail of `tokenade read`: booking the gain, recovery and re-delivery dedup.

use super::*;

pub(super) fn record_read_gain(
    winning_prog: Option<&str>,
    cmd_hint: Option<&str>,
    label: &str,
    effective_sav: Savings,
) {
    match winning_prog {
        // The hint won: name the program, and book it through the cmd-aware
        // record so the Commands panel can see it. `covered = true` because a
        // named compactor is exactly what "command-specific" means here.
        Some(prog) => {
            if tokenade_core::gain::worth_recording(
                effective_sav.tokens_before as u64,
                effective_sav.tokens_after as u64,
                "auto-compact",
            ) {
                // `op` stays "auto-compact" on purpose. It is what every row
                // this path has ever written carries, the dashboard groups by
                // it, and `worth_recording` has op-keyed exemptions — moving
                // the taxonomy to buy a label would trade one reporting bug
                // for another. The program goes where the Commands panel
                // actually reads it: the `cmd` field.
                gain_log::record_cmd(
                    "cli",
                    "auto-compact",
                    &redact::redact(cmd_hint.unwrap_or(prog)),
                    effective_sav,
                    prog,
                    true,
                );
            }
        }
        None => log_gain(label, "auto-compact", effective_sav),
    }
}

pub(super) fn attach_recovery(
    bounded: String,
    file_path: Option<&str>,
    src: &str,
    effective_sav: Savings,
    hint: &tokenade_core::disclose::SourceHint,
) -> String {
    // Recovery for what the fold DROPPED, in the shape the SOURCE allows.
    // Piped input has no fallback at all, and this is where the loss is
    // largest: 1.5 MB of log through `tokenade read -` comes back as one shaped
    // line, which is the right answer and was, until now, the only surviving
    // copy — so it gets a stash and a hash.
    //
    // A FILE still needs no stash; the path the agent typed holds every byte.
    // But this branch used to justify saying NOTHING with "the disclose footer
    // already says to grep or re-read it", and that footer does not exist here:
    // measured 2026-09-04 at 44 KB, 454 KB and 4.6 MB, the file route printed
    // no recovery line at any size, while the installed guidance sends the
    // agent looking for a hash in a banner that is never emitted.
    let dropped = effective_sav
        .tokens_before
        .saturating_sub(effective_sav.tokens_after);
    match file_path {
        None => crate::wrap::attach_drop_recovery(
            bounded,
            src,
            dropped,
            effective_sav.tokens_before,
            hint,
            // The ledger's name for this route, not a second vocabulary.
            "auto-compact",
        ),
        // A file needs no stash, but it does need the sentence: this route
        // printed no footer at all, at any size.
        Some(p) => crate::wrap::nudges::attach_path_recovery(
            bounded,
            p,
            dropped,
            effective_sav.tokens_before,
            "auto-compact",
        ),
    }
}

pub(super) fn dedup_redelivery(
    bounded: String,
    file_path: Option<&str>,
    src: &str,
    label: &str,
) -> String {
    // The same hole again, on the OTHER command — and this is the one the six plugin
    // bridges call. `cmd_wrap` was fixed on 2026-08-08; `cmd_auto` has the same
    // shape and was not. Measured the same day on a fresh HOME: 841 232 bytes
    // of unrecognised text through `tokenade read -` came out at 4 843 (183 397
    // tokens down to ~1 200) and wrote **zero** ledger rows — the generic pass
    // saved nothing, so `worth_recording` closed the gate, and then the stash
    // folded 40x with nobody counting.
    //
    // Worse than the `wrap` case, which at least booked the compactor's own
    // row. Here a bridge folds a large tool result and the dashboard shows
    // nothing at all: a channel that works and shows up as a zero.
    //
    // The two rows tile and cannot overlap: the compactor's spans raw ->
    // compacted, this one compacted -> delivered, and `after` is taken on the
    // FINAL string so the recovery pointer's own bytes are never credited.
    // DEDUP OF RE-DELIVERIES — the half of the dedup layer `read` never had.
    //
    // `tokenade read` is the command every plugin BRIDGE calls (opencode,
    // cline, openclaw, pi, kilo, hermes), and it was the only delivery path in
    // the product that never spoke to `dedup_ref`. Measured on the compat bench
    // 2026-08-18, all three OS: the same bytes through `tokenade read -` twice
    // came back the same size both times, on eighteen of the twenty-four
    // agents. The dedup layer was not missing there — its PRECONDITION was
    // never supplied, because nothing on the bridge path set a session.
    //
    // The gate is `wrap`'s, unchanged and unduplicated: fold to a §ref only
    // when THIS session provably delivered these exact bytes and no /compact
    // has dropped them since. Without `TOKENADE_SESSION` it never folds, which
    // is why the bridges now set one — a bridge module is loaded once per agent
    // process, so its own key proves exactly what the rule asks.
    //
    // Skipped when the delivery is already a pointer: `maybe_stash` above may
    // have turned this into one, and a pointer to a pointer buys nothing.
    if bounded.contains("§ref:") {
        bounded
    } else {
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        // Stdin has no stable identity across calls, so the key is what came
        // IN. A file has one, and it is the path.
        let key = match file_path {
            Some(p) => format!("read:{p}"),
            None => format!(
                "read:-:{}",
                tokenade_core::dedup_ref::hash_content(src.as_bytes())
            ),
        };
        let safe_label = redact::redact(file_path.unwrap_or("-"));
        // The bytes as READ, before this route compacted them.
        let raw_fp = tokenade_core::dedup_ref::hash_content(src.as_bytes());
        crate::wrap::fold_or_register_dedup(
            bounded,
            crate::wrap::DedupSite {
                channel: "read",
                op: "read_dedup",
                cwd: &cwd,
                key: &key,
                shell_cmd: "",
                safe_label: &safe_label,
                filter_label: label,
                session: None,
                // Keyed on the bytes as read, not on what we delivered.
                raw_fingerprint: &raw_fp,
            },
        )
    }
}
