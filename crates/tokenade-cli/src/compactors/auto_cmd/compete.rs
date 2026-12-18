//! The named command against content detection: the smaller delivery wins.

use super::*;

/// Returns the delivered text, its savings, and the program that won (if the hint did).
pub(super) fn compete_with_hint(
    cmd_hint: Option<&str>,
    src: &str,
    out: String,
    sav: Savings,
) -> (String, Savings, Option<String>) {
    // A named command does NOT win by default — it competes. Measured
    // 2026-08-07 on the same corpus: the hint takes `git log --oneline` from
    // 16 199 bytes (detection folds nothing) down to 4 124, and takes
    // `ls -la` from 332 UP to 5 875, because the generic archetype pass beats
    // the `ls` compactor on that shape. Picking the smaller of the two is the
    // only rule that never regresses — the same lesson as the "greedy detect"
    // negative: compare DELIVERED output, never trust a module to be better
    // because it is more specific.
    // Which program won, not just what it produced. The ledger row is written
    // ~100 lines below from `kind`, and `kind` is the CONTENT-detected format —
    // so a `git log` folded by the hint path was booked as `auto:unknown`, with
    // no `cmd` field at all. Measured 2026-08-08 through the opencode bridge:
    // 29 115 -> 4 569 bytes, credited to agent `opencode`, labelled
    // `auto:unknown`. That is the six plugin-bridge agents' entire traffic
    // arriving in the Commands panel as one anonymous bucket — the same shape
    // as the 14.6k Codex shim events that were invisible there until the
    // basename was threaded through `record_cmd`.
    let mut winning_prog: Option<String> = None;
    let (out, sav) = match cmd_hint.and_then(|c| {
        // The same reader `wrap` would have applied to this command — its
        // meaningful segment through `filter_command` — beside each program's
        // own compactor. `dispatch_named` alone misses every arm of the
        // command dispatcher: `dotnet build` (57 kB, 122 warnings) was left to
        // content sniffing, which took it for an archive listing (2026-10-05).
        let seg = tokenade_core::command_rewrite::meaningful_segment(
            tokenade_core::filter::strip_leading_comment_lines(c),
        );
        let argv: Vec<String> = seg.split_whitespace().map(String::from).collect();
        let by_command = Some(tokenade_core::filter::filter_command_fail_open(&argv, src))
            .filter(|r| r.is_command_specific() && r.output.len() < src.len())
            .map(|r| {
                (
                    tokenade_core::command_rewrite::first_program_token(seg),
                    r.output,
                    true,
                )
            });
        hint_programs(c)
            .into_iter()
            .filter_map(|prog| {
                tokenade_core::cmd::dispatch_named(prog, src).map(|f| (prog, f, false))
            })
            .chain(by_command)
            .min_by_key(|(_, f, _)| f.len())
    }) {
        // Against what `wrap` would have delivered, sniffing the bytes wins
        // only by being shorter WITHOUT losing a word it kept — the rule
        // `filter::safety` applies to the same two candidates. Shorter alone
        // let a misread win: 556 bytes of "archive listing" against 1 372 of
        // warnings, files and verdict. A bare program compactor keeps the
        // plain size contest (`ls -la /usr/bin`: a 6 kB head-and-tail cut
        // against the 1 kB census — measured, unchanged).
        Some((prog, folded, as_wrap))
            if folded.len() < out.len()
                || (as_wrap && !tokenade_core::filter::keeps_every_word_of(&out, &folded)) =>
        {
            let sav = Savings::new(
                tokenade_core::tokenizer::estimate(src),
                tokenade_core::tokenizer::estimate(&folded),
            );
            winning_prog = Some(prog.to_string());
            (folded, sav)
        }
        _ => (out, sav),
    };
    (out, sav, winning_prog)
}
