//! Everything `tokenade read` must catch BEFORE it decodes bytes as text:
//! documents, media, images, other binaries, and the one read a pipe allows.

use super::*;

/// A path that is not a regular file (a pipe, `<(cmd)`), read ONCE.
///
/// `Err` carries the exit code to return now.
pub(super) fn read_non_regular(p: &std::path::Path) -> Result<String, i32> {
    match crate::bounded_input::read_path_bounded(p) {
        Ok(bytes) => {
            if let Some(kind) = tokenade_core::disclose::detect_binary(&bytes) {
                return Err(serve_binary_named_bytes(bytes, &kind, Some(p)));
            }
            Ok(tokenade_core::text_encoding::decode(&bytes)
                .map(|(t, _)| t)
                .unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned()))
        }
        Err(e) => {
            eprintln!("tokenade read: {}: {e}", p.display());
            Err(1)
        }
    }
}

/// Documents and media go to their own readers; `Some` is the exit code.
pub(super) fn hand_off_document_or_media(
    rest: &[String],
    prompt: Option<&str>,
    frames: Option<usize>,
    path_is_regular: bool,
) -> Option<i32> {
    // A document is not text, and this path reads text. `read` is advertised as
    // the entry point for a blob whose format you do not know, but a .docx /
    // .pdf / .epub went through a lossy UTF-8 decode BEFORE detection ran —
    // measured: 1 of 10 planted facts recoverable, the rest served back as raw
    // deflate bytes. `web` already owns the byte-accurate document path
    // (extraction, spreadsheet skeletons, per-format budgets), so hand over to
    // it rather than grow a second one. Flags pass through untouched, `--prompt`
    // included.
    if let Some(first) = rest.first().filter(|a| a.as_str() != "-") {
        if !first.starts_with('-')
            && path_is_regular
            && tokenade_core::docs::detect_format_at(std::path::Path::new(first.as_str())).is_some()
        {
            // Rebuild argv for `web`: it parses --prompt itself.
            let mut fwd: Vec<String> = rest.to_vec();
            if let Some(q) = prompt {
                fwd.push("--prompt".to_string());
                fwd.push(q.to_string());
            }
            return Some(cmd_web(&fwd));
        }
    }
    // Media is not text either, and the text path is WORSE than useless on it:
    // a media file is no `docs::Format`, so it used to reach the UTF-8
    // compactor, which lossy-decoded the bytes and INFLATED them — measured, a
    // 30 s mp3 served 107 138 tokens of garbage and a 10 s mp4 58 450, more
    // output than input for zero information. Intercept before any read.
    if let Some(first) = rest.first().filter(|a| a.as_str() != "-") {
        if !first.starts_with('-') {
            let p = std::path::Path::new(first.as_str());
            if let Some(kind) = path_is_regular
                .then(|| tokenade_core::media::detect_media_at(p))
                .flatten()
            {
                return Some(serve_media(p, kind, prompt, frames));
            }
        }
    }
    None
}

/// Emit a named, byte-free view of a file that is not text.
///
/// Two families reached the text path and printed their own bytes as mojibake:
/// images at any size, and any binary small enough to sit under the stash
/// threshold — a threshold written for text, applied to bytes. Both are the
/// same mistake, so both go through one function: once a file is known not to
/// be text, its bytes are never printed, whatever its size.
pub(super) fn serve_binary_named(p: &std::path::Path, label: &str) -> i32 {
    match crate::bounded_input::read_path_bounded(p) {
        Ok(b) => serve_binary_named_bytes(b, label, Some(p)),
        Err(e) => {
            eprintln!("tokenade read: {}: {e}", p.display());
            1
        }
    }
}

/// Same rule, for bytes that have no path — stdin. `curl -s <url> | tokenade
/// read -` is a documented pattern, and a piped PNG came back as 2.2x its own
/// size in mojibake: the stdin branch decodes lossily with no look at the
/// bytes, so the sniff that protects the file path never ran here.
pub(super) fn serve_binary_named_bytes(
    bytes: Vec<u8>,
    label: &str,
    p: Option<&std::path::Path>,
) -> i32 {
    let n = bytes.len();
    // The hint carries the PATH when there is one, and `SourceHint::File`
    // already says why: "files have authoritative extensions, we shouldn't
    // second-guess them". Passing `Unknown` from here threw that away, and
    // the sniffer only knows the formats `infer` has a magic number for.
    // Measured 2026-09-04 on a 120x80 TGA and a Radiance HDR: both were
    // DECODED — the line above says `[tokenade:image 120x80]` — and then
    // stashed as `<hash>.bin` under "Binary content … Inspect with: file,
    // xxd, hexdump", the advice an unrecognised blob gets. Two surfaces,
    // one truth: the half that knew it was an image did not tell the half
    // that names the file.
    let summary = tokenade_core::disclose::maybe_stash_bytes(
        bytes,
        match p {
            Some(path) => tokenade_core::disclose::SourceHint::File(path.to_path_buf()),
            None => tokenade_core::disclose::SourceHint::Unknown,
        },
    );
    if summary.starts_with("[disclose:") {
        println!("[tokenade:{label}] {summary}");
    } else {
        // Under the stash threshold: say what it is, and where it is when
        // there is a where. Piped input has no path, and saying so is better
        // than printing bytes nobody can read.
        match p {
            Some(path) => println!(
                "[tokenade:{label} {n} bytes] not shown — this file is not text. \
             It is at {}.",
                path.display()
            ),
            None => {
                println!("[tokenade:{label} {n} bytes] not shown — the piped input is not text.")
            }
        }
    }
    0
}

/// Images, then any other binary; `Some` is the exit code.
pub(super) fn name_image_or_binary(rest: &[String], path_is_regular: bool) -> Option<i32> {
    // Images are the THIRD family this function has had to intercept before the
    // text read, after documents and after media — and each earlier fix carried
    // the same measurement: a lossy UTF-8 decode of binary INFLATES it and
    // returns nothing. Measured here on a 2 931-byte PNG: 2 910 bytes of
    // mojibake, byte-for-byte useless. A big one escaped only because the
    // binary sniffer caught it further down; small ones went straight through.
    //
    // A terminal cannot show pixels, so the honest answer is the one an
    // unrecognised binary already gets: say what it is, keep the exact bytes,
    // and hand back a pointer. (The Read-tool interception is a different
    // surface and keeps converting images for the model.)
    if let Some(first) = rest
        .first()
        .filter(|a| a.as_str() != "-" && !a.starts_with('-'))
    {
        let p = std::path::Path::new(first.as_str());
        if let Some((dims, note)) = tokenade_core::media::image_read(p) {
            let Some(note) = note else {
                return Some(serve_binary_named(p, &dims));
            };
            println!("{note}");
            return Some(0);
        }
    }
    // Anything else that is not text. The stash sniffer already knows every
    // family (archive, database, wasm, class, ELF, font…) — it simply was not
    // consulted on this path until the content was big enough to reach it, so
    // a 30-byte gzip printed itself while a 123-byte one was named correctly.
    // Sniffing a prefix costs one small read and closes the family at every
    // size instead of one format at a time.
    if let Some(first) = rest.first().filter(|a| a.as_str() != "-") {
        if !first.starts_with('-') && path_is_regular {
            let p = std::path::Path::new(first.as_str());
            let head = std::fs::File::open(p).ok().and_then(|mut f| {
                use std::io::Read as _;
                let mut buf = Vec::new();
                f.by_ref()
                    .take(8192)
                    .read_to_end(&mut buf)
                    .ok()
                    .map(|_| buf)
            });
            if let Some(kind) = head
                .as_deref()
                .and_then(tokenade_core::disclose::detect_binary)
            {
                return Some(serve_binary_named(p, &kind));
            }
        }
    }
    None
}

/// Piped stdin, when no path was named. `Ok(None)`: nothing was read here.
///
/// `Err` carries the exit code to return now.
pub(super) fn read_piped_stdin(rest: &[String]) -> Result<Option<String>, i32> {
    let reading_stdin = !rest
        .iter()
        .any(|a| !a.starts_with('-') && a.as_str() != "-");
    if reading_stdin {
        use std::io::{IsTerminal as _, Read as _};
        if !std::io::stdin().is_terminal() {
            // Capped: `yes | tokenade read -` reached 50 GB and was
            // OOM-killed before this.
            let Ok(bytes) = crate::bounded_input::read_stdin_bytes() else {
                eprintln!("tokenade read: failed to read stdin");
                return Err(1);
            };
            if let Some(kind) = tokenade_core::disclose::detect_binary(&bytes) {
                return Err(serve_binary_named_bytes(bytes, &kind, None));
            }
            // Zero bytes is not input. `is_terminal()` above already catches
            // the interactive case, but an agent harness hands us a non-tty
            // stdin that is simply empty (`/dev/null`, a closed pipe), and the
            // empty string then flowed all the way through: `tokenade read`
            // with no argument answered
            // `§ref:e3b0c44298fc§ (~0 tokens / 0 bytes, identical to a prior
            // call — ask it what you need)` — a recovery pointer to nothing,
            // and an invitation to spend a turn asking it questions. That is
            // the shape already refused elsewhere: a summary that counts
            // several things and finds none of them is not served.
            //
            // Which of the two answers depends on whether stdin was ASKED for.
            // An explicit `-` means "here is my stdin", and a producer that
            // legitimately emitted nothing (`grep pat f | tokenade read -`
            // with no match) is not a usage error — it gets silence and a
            // success code. A bare `tokenade read` is a forgotten path.
            if bytes.is_empty() {
                if matches!(rest.first().map(String::as_str), Some("-")) {
                    return Err(0);
                }
                eprintln!(
                    "usage: tokenade read <file>|-\n  \
                     nothing arrived on stdin and no file was named."
                );
                return Err(2);
            }
            return Ok(Some(String::from_utf8_lossy(&bytes).into_owned()));
        }
    }
    Ok(None)
}
