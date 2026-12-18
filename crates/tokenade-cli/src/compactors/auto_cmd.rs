//! **`tokenade auto`: guess the format, then fold.**
//!
//! The command that does not know what it receives. Detector ORDER carries
//! meaning and every exception is commented in place — an over-greedy
//! detector placed first disarms all those after it, and that has happened.

use super::*;
// See the note in `compactors.rs`: the explicit import resolves the ambiguity.
use super::delivery::slice_lines;

mod args;
mod compete;
mod deliver;
mod intake;

use args::{parse_read_args, ReadArgs};
use compete::compete_with_hint;
use deliver::{attach_recovery, dedup_redelivery, record_read_gain};
use intake::*;

pub(crate) fn cmd_auto(rest: &[String]) -> i32 {
    let ReadArgs {
        prompt,
        cmd_hint,
        frames,
        line_range,
        rest: rest_owned,
    } = match parse_read_args(rest) {
        Ok(a) => a,
        Err(rc) => return rc,
    };
    let rest: &[String] = &rest_owned;
    // Every detector below sniffs by REOPENING the path. That is free on a
    // regular file and destructive on anything else: reading a prefix from a
    // pipe consumes it, and the read that follows finds an empty stream. Three
    // detectors in a row each ate part of it, so `tokenade read <(git diff)` —
    // an ordinary way to hand a command's output over — answered with a single
    // newline. For a non-regular path there is exactly one safe move: read it
    // ONCE, then decide from the bytes, which is what the piped-stdin branch
    // further down has always done.
    let mut piped_text: Option<String> = None;
    let named_path = rest
        .first()
        .filter(|a| a.as_str() != "-" && !a.starts_with('-'))
        .map(|a| std::path::PathBuf::from(a.as_str()));
    let path_is_regular = named_path
        .as_deref()
        .map(|p| std::fs::metadata(p).map(|m| m.is_file()).unwrap_or(true))
        .unwrap_or(true);
    if let Some(p) = named_path.as_deref().filter(|_| !path_is_regular) {
        match read_non_regular(p) {
            Ok(t) => piped_text = Some(t),
            Err(rc) => return rc,
        }
    }
    if let Some(rc) = hand_off_document_or_media(rest, prompt.as_deref(), frames, path_is_regular) {
        return rc;
    }
    if let Some(rc) = name_image_or_binary(rest, path_is_regular) {
        return rc;
    }
    match read_piped_stdin(rest) {
        Ok(Some(t)) => piped_text = Some(t),
        Ok(None) => {}
        Err(rc) => return rc,
    }
    let src = match piped_text {
        Some(t) => t,
        None => match read_stdin_or_file_with_tty_hint(
        rest,
        "read",
        "  detect format and dispatch to the right compactor (the catch-all entry point)\n  \
         pipe input:    `curl -s api/x | tokenade read -`\n  \
         from file:     `tokenade read blob.txt`\n  \
         ask a question: `tokenade read big.log --prompt \"why did the deploy fail\"`\n  \
                         (retrieves the relevant passages instead of folding the whole thing;\n  \
                         ask several at once with commas: `--prompt \"why did it fail, which step, how to retry\"`)\n  \
         audio/video:    `tokenade read talk.mp4` → what it is + transcript (sidecar/embedded\n  \
                         subtitles, else local whisper when installed); `--prompt` questions it,\n  \
                         `--frames [N]` adds deduplicated still frames (video only, ~1.5k tok each)",
    ) {
            Ok(s) => s,
            Err(code) => return code,
        },
    };
    // The slice happens HERE, at the one place the text exists and before any
    // detector sees it: a compactor asked to fold lines 120-260 must be given
    // lines 120-260, not the whole file and a note.
    let src = match slice_requested(src, line_range) {
        Ok(s) => s,
        Err(rc) => return rc,
    };
    // "Was the question actually applied?" is asked ONCE, downstream, by the
    // code that ran the retrieval and therefore knows — see `unanswered` and
    // the `None` arms below.
    //
    // It used to be answered TWICE. An advisory stood here and re-decided the
    // question from the source's FORMAT: `--prompt` on plain text was declared
    // a no-op, on the ground that retrieval lived on the document path
    // (`docs::detect_format_at` → pdf/docx/xlsx/epub…) and on `web`. That was
    // true when it was measured on 2026-08-07 — the same file came back at
    // 38 352 bytes with no prompt, with one question and with two.
    //
    // It stopped being true, and the note stayed. The scoped-extract dispatch
    // below is gated on nothing but a non-empty prompt: no format filter, no
    // document check. Measured 2026-08-26 on a 14 487-byte markdown handbook:
    // 3 084 bytes without the prompt against 678 WITH it, ending on the
    // passage that answers — a real retrieval, 4.5x smaller. And the agent was
    // told, on stderr, that its question had been ignored and that what
    // followed was "not an answer".
    //
    // That is worse than the silence this advisory was added to break: an
    // agent that believes it was not answered re-reads the whole file. The
    // decline case it existed for is already covered downstream, by the code
    // that watched the retrieval decline instead of guessing from an
    // extension.
    // Already folded by another tokenade channel → pass it through.
    //
    // One authority per payload. The plugin
    // bridges guard on "did it get shorter", which is not the same question —
    // MEASURED 2026-08-07, folding a git log twice went 16 198 → 4 124 → 4 070,
    // and a third pass came back to 4 071. Each extra pass is a second
    // authority chewing on a summary, and it does not even converge. The
    // shim-then-plugin path on Linux hits exactly this: the shim folds the
    // command output, then the plugin folds the fold.
    //
    // `fold_marker` answers the right question, and the hash-length rule keeps
    // prose that merely MENTIONS `expand-ref` from tripping it.
    //
    // Two bounds on that passthrough, both measured 2026-08-08 once
    // `fold_marker` learnt to recognise banners and elision footers — the
    // signal it was missing on most real folds:
    //
    // * **stdin only.** A FILE the agent asked to read is a document, and a
    //   document that quotes a tokenade banner (this repo's own docs do) must
    //   still be compacted on request.
    // * **redact before printing.** The old trigger was an `expand-ref` or
    //   `§ref:` hash, which only tokenade emits, so the bytes had already been
    //   through `redact_for_model`. A banner line has not: any input can carry
    //   one. Serving `src` verbatim leaked a live `sk-ant-api03-…` out of a
    //   document that the same binary redacted one commit earlier. Same class
    //   as #903, and the same fix — scrub at the print site.
    let from_stdin = matches!(rest.first().map(String::as_str), Some("-") | None);
    if from_stdin && tokenade_core::fold_marker::already_folded(&src) {
        tokenade_core::debug_log::log(
            "read",
            "already_folded_passthrough",
            serde_json::json!({ "bytes": src.len() }),
        );
        print!("{}", passthrough_text(&src));
        return 0;
    }
    // #571 — when a file path is on argv (i.e. NOT stdin), pass it to
    // compact_with_path_hint so the #570 source-code-extension reject
    // fires. Without this, `tokenade read src/foo.rs` falls through to
    // bare auto::compact and source code can still be mis-detected as
    // SERP/INI/cmake etc. (the same class as the Read pretool fix).
    let file_path: Option<&str> = match rest.first().map(String::as_str) {
        Some("-") | None => None,
        Some(p) => Some(p),
    };
    // A named command wins over sniffing: it is the one thing the detector
    // cannot infer from bytes, and it is what selects the git/cargo/docker/…
    // compactors. Falls through to detection when the program has no
    // dedicated compactor or when its compactor declines this text.
    // Source code reaches this command as bytes with a KNOWN extension, and
    // `compact_with_path_hint` deliberately rejects source from the
    // format-specific compactors (#570) — which left `tokenade read foo.go`
    // returning the file whole while READING the same path through the hook
    // stripped its comments. Same rule, same two stages, one declarer.
    //
    // The hook's editable-source exception is carried over: a source file
    // inside a git work tree and under the ceiling is what the agent is about
    // to EDIT, and an Edit is matched against the bytes it was shown.
    if let Some(rc) = try_source_strip(file_path, &src, prompt.as_deref()) {
        return rc;
    }
    let (kind, out, sav) = match file_path {
        Some(p) => auto::compact_with_path_hint(&src, p),
        None => auto::compact(&src),
    };
    // Let the competing candidates run, exactly as the COMMAND path does.
    // They lived inside `filter::auto_or_generic`, which this path never
    // reaches, so the same bytes folded very differently depending on whether
    // tokenade RAN the command or was handed the file. Measured 2026-08-26 on
    // a 94 890-byte tar listing of 1 500 entries: 39 538 bytes here against
    // ~1 600 through `wrap`. See `filter::best_auto_candidate`.
    let (auto_label, out, sav) = tokenade_core::filter::structured_or_generic(
        &src,
        sav.tokens_before,
        kind,
        out,
        sav,
        tokenade_core::filter::Unclaimed::Keep,
    );
    let (out, sav, winning_prog) = compete_with_hint(cmd_hint.as_deref(), &src, out, sav);
    // The post-passes both doors owe. They lived inside
    // `filter_command`, so this path reached none of them: measured on a
    // BuildKit-style log that redraws four lines with `ESC[4A` thirty times,
    // `wrap` delivered 267 bytes and `read` delivered 4 678. No `argv` here,
    // which is exactly right — the one command-specific pass
    // (`drop_build_artifact_lines`) self-disables on an empty argv and the
    // other three apply. See `filter::shrink_only_post_passes`.
    let (out, sav) = match tokenade_core::filter::shrink_only_post_passes(&[], &src, &out) {
        Some(folded) => {
            let after = tokenade_core::tokenizer::estimate(&folded);
            (folded, Savings::new(sav.tokens_before, after))
        }
        None => (out, sav),
    };
    // L81 — anti-inflation guard via shared helper. User explicitly
    // asked `tokenade read` to compact; serving inflated output would
    // be opposite of intent. Same pattern as MCP auto_compact tool.
    let raw_owned = src.clone();
    let (mut effective, effective_sav) =
        tokenade_core::fold_count::pick_compact_or_raw(raw_owned, out, sav, || {
            tokenade_core::tokenizer::estimate(&src)
        });
    // #903 — second leak vector. The #902 fix scrubs the
    // inflation-fallback path inside the helper, but Kind::Unknown
    // passthrough (input too tiny / content not detected) returns
    // raw bytes through the equal-tokens branch where the helper
    // doesn't intervene. Repro: a 1-line `.env` below the env_dump
    // detector's ≥3-line threshold → Unknown → passthrough →
    // cleartext API_KEY served back. Belt-and-suspenders scrub
    // here at the print site; idempotent on already-redacted
    // compactor output (redact() is a no-op when no patterns
    // match — Cow-based, see #895).
    let redaction_fired = {
        let scrubbed = tokenade_core::redact::redact_for_model(&effective);
        let fired = scrubbed != effective;
        effective = scrubbed;
        fired
    };
    // Tell the caller that the difference is a REMOVED SECRET, not a fold.
    //
    // Every plugin bridge accepts our stdout only when it is strictly SHORTER
    // than what it sent — a sound rule for compaction and a wrong one for
    // redaction, because redaction routinely makes text LONGER: `API_KEY=k0`
    // (10 chars) becomes `API_KEY=<redacted>` (18). Measured 2026-08-08 on
    // three ~2 kB payloads well above every bridge's floor, the scrubbed
    // output grew by ~10% each time, so all five bridges discarded it and the
    // model received the raw key. The bridges cannot tell "longer because we
    // failed" from "longer because we removed something" without this line.
    //
    // stderr, so stdout stays byte-identical (no dedup or cache disturbance) —
    // same posture as the other advisories in this function.
    if redaction_fired {
        eprintln!(
            "{REDACTION_SIGNAL} this output has secrets removed. Take it even if it is \
             LONGER than what you sent."
        );
    }
    let inflated = sav.tokens_after > sav.tokens_before;
    // Retrieve, if asked. Runs AFTER compaction so the extractor sees the same
    // distilled text the agent would otherwise read, and after redaction so a
    // scoped extract can never surface a secret the full serve would have
    // hidden. Declining (vague question, no lexical anchor, embedder offline)
    // falls back to the compacted text — never below it.
    // Was a question actually asked? The `None` arms below serve the document
    // instead of an answer, and until now they did it silently — so a question
    // the source cannot answer came back looking exactly like one it could,
    // and the passages read as the answer. Saying "this is the document, not
    // your answer" is the whole difference between a miss and a wrong answer.
    // Source id = the path when reading a file; stdin has no stable identity
    // across calls, so key on the content instead.
    let source = rest
        .first()
        .filter(|a| a.as_str() != "-")
        .cloned()
        .unwrap_or_else(|| tokenade_core::dedup_ref::hash_content(effective.as_bytes()));
    let asked = prompt.as_deref().is_some_and(|p| !p.trim().is_empty());
    // The question is asked of the SOURCE (redacted), not of the fold: a
    // 4 000-item JSON array folded to its schema and three examples cannot
    // say what `svc-1234`'s timeout is, and the reader was sent the schema —
    // under a footer that recommended this very `--prompt` (2026-10-03).
    // Same defect as `web --prompt` on the capped view; see
    // `feedback_a_retriever_must_read_the_source_not_a_reduced_view`.
    let search = asked.then(|| tokenade_core::redact::redact_for_model(&src));
    let (effective, scoped) = retrieve_or_note(
        effective,
        search.as_deref(),
        prompt.as_deref(),
        &source,
        effective_sav.tokens_after,
    );
    let (effective, effective_sav, label) = label_scoped(
        effective,
        effective_sav,
        scoped,
        inflated,
        &auto_label,
        &src,
        rest.first().map(String::as_str),
    );
    record_read_gain(
        winning_prog.as_deref(),
        cmd_hint.as_deref(),
        &label,
        effective_sav,
    );
    // UNIVERSAL SIZE BACKSTOP. Every compactor above is a bet
    // that we recognised the format; when the bet loses, this path used to
    // `println!` whatever came back, however large. Measured: a 23 MB sitemap
    // returned 23 352 815 bytes — ~5.8M tokens from one call — because the
    // generic XML pass only strips whitespace.
    //
    // A per-format compactor cannot be the answer: sitemaps were today's case
    // and the next unrecognised format is unknowable. `maybe_stash` already is
    // the answer — it writes the full text to the stash and returns a pointer
    // with `expand-ref --prompt / --grep / --raw` instructions — and it was
    // simply not wired here. Its own doc-comment records that this guard "lived
    // in 3 of 8+ call paths and every new path re-created the bug"; this was
    // one of the paths.
    //
    // `read_threshold_tokens` (not the lower incidental one) because
    // `tokenade read <file>` is a DELIBERATE read: the agent chose this file
    // and should get it inline up to a higher bar.
    let hint = match file_path {
        Some(p) => tokenade_core::disclose::SourceHint::File(std::path::PathBuf::from(p)),
        None => tokenade_core::disclose::SourceHint::web(),
    };
    // Measured BEFORE the stash, so the fold below can be credited. Same exact
    // byte floor as `cmd_wrap`: a token is at least one
    // byte, so a string shorter than the threshold cannot exceed it in tokens
    // and `maybe_stash` cannot fire.
    // Byte fidelity, before anything is bounded: a rebuild that changed only
    // the line endings has compacted nothing, and `tokenade read x.md > y.md`
    // would silently rewrite the file. Same rule as `read`'s trailing-newline
    // fidelity, one layer up. MEASURED 2026-09-04: a 29-byte CRLF markdown came
    // back as 26 bytes of the same words, and a 15-byte CRLF csv the same way.
    let effective: String = if tokenade_core::filter::differs_only_in_line_endings(&src, &effective)
    {
        src.clone()
    } else {
        effective
    };
    let bounded = bound_delivery(effective, hint.clone(), "auto-compact");
    // `bound_delivery` REBUILDS the text — for markdown it returns an outline
    // of it — so the note added above does not survive into what the agent
    // reads. Measured on a 127 824-byte markdown asked a question nothing in
    // it answers: `mode=md-outline`, 4 699 bytes, and no note, while the same
    // question on a document served whole says so. An outline of section
    // titles reads even more like a curated answer than the document does,
    // which is exactly the confusion the note exists to prevent — "a question
    // the source cannot answer came back looking exactly like one it could".
    let bounded = if asked
        && !label.ends_with(":scoped")
        && bounded.len() >= UNANSWERED_NOTE_MIN_CHARS
        && !bounded.contains(UNANSWERED_NOTE)
    {
        format!("{UNANSWERED_NOTE}\n{bounded}")
    } else {
        bounded
    };
    let bounded = attach_recovery(bounded, file_path, &src, effective_sav, &hint);
    let bounded = dedup_redelivery(bounded, file_path, &src, &label);
    // The caller's own bytes need no terminator; a VIEW does. `println!` gave
    // one to both: measured 2026-09-04, `tokenade read <file>` returned 26
    // bytes for a 25-byte file with no trailing newline, and 28 for a 27-byte
    // file that HAD one — a blank line appended to every ordinary read, and a
    // corrupted copy under `> file`. `wrap` and `filter` were fixed to ask
    // this question through one declarant; `read`, the content entry point,
    // was still answering it with `println!`.
    let passed_through = bounded == src;
    print!("{bounded}");
    if crate::wrap::needs_terminator(&bounded, passed_through) {
        println!();
    }
    0
}

/// The requested `--lines` range, cut before any detector sees the text.
fn slice_requested(src: String, line_range: Option<(usize, usize)>) -> Result<String, i32> {
    Ok(match line_range {
        None => src,
        Some((from, to)) => match slice_lines(&src, from, to) {
            Some((body, first, last, total)) => {
                format!("[tokenade: lines {first}-{last} of {total}]\n{body}\n")
            }
            None => {
                let total = src.lines().count();
                eprintln!("tokenade read: line {from} is past the end of a {total}-line file");
                return Err(2);
            }
        },
    })
}

#[allow(
    clippy::too_many_arguments,
    reason = "the values the scoped/unscoped decision reads, already computed by the caller"
)]
fn label_scoped(
    effective: String,
    effective_sav: Savings,
    scoped: bool,
    inflated: bool,
    auto_label: &str,
    src: &str,
    first_arg: Option<&str>,
) -> (String, Savings, String) {
    // The numbers must be the FILE's, so they are matched against `src` — the
    // bytes as they are on disk — and not against the compacted view the
    // extractor worked on. Measured 2026-09-03 while writing this: annotating
    // against the view put a passage at "lines 124-134" of PATCHNOTES.md,
    // where both of those lines are blank. A passage the file cannot confirm
    // is left unlabelled.
    let effective = if scoped {
        let labelled = annotate_passage_lines(&effective, src);
        if labelled.contains("[line") {
            hint_line_range_once(first_arg.unwrap_or("<file>"));
        }
        labelled
    } else {
        effective
    };
    let (effective_sav, label) = if scoped {
        let mut s = effective_sav;
        s.tokens_after = tokenade_core::tokenizer::estimate(&effective);
        (s, format!("{auto_label}:scoped"))
    } else if inflated {
        (effective_sav, "auto:passthrough_inflated".to_string())
    } else {
        (effective_sav, auto_label.to_string())
    };
    (effective, effective_sav, label)
}

#[cfg(test)]
mod label_tests {
    use super::*;

    /// An output the compactor made LARGER is booked under its own label, so
    /// the dashboard does not credit it to the compactor that lost.
    #[test]
    fn an_inflated_unscoped_read_is_labelled_passthrough_inflated() {
        let sav = Savings::new(100, 100);
        let (text, got, label) =
            label_scoped("body".into(), sav, false, true, "auto:json", "body", None);
        assert_eq!(text, "body");
        assert_eq!(label, "auto:passthrough_inflated");
        assert_eq!((got.tokens_before, got.tokens_after), (100, 100));
        let (_, _, label) =
            label_scoped("body".into(), sav, false, false, "auto:json", "body", None);
        assert_eq!(label, "auto:json");
    }
}
