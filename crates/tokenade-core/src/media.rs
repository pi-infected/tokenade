//! Audio / video handling.
//!
//! Media is not text, and the text path is actively harmful on it: a media file
//! is not a `docs::Format`, so it used to fall through to the UTF-8 text
//! compactor, which lossy-decoded the bytes into replacement characters and
//! INFLATED them. Measured before this module existed: a 30 s / 240 KB mp3
//! served **107 138 tokens** of garbage, and a 10 s mp4 served 58 450 — more
//! output than input, for zero information.
//!
//! What a model actually needs from a media file is (a) what it IS (duration,
//! codecs, resolution, tracks) and (b) what is SAID in it. (a) is ~30 tokens of
//! `ffprobe`; (b) is a transcript, which is ordinary text and therefore flows
//! into the machinery the rest of tokenade already has: under the tout-vs-RAG
//! threshold it is served whole, above it the agent asks it questions.
//!
//! `ffmpeg`/`ffprobe`/`whisper` are OPTIONAL, never runtime dependencies (the
//! poppler/soffice precedent: test oracles only). Without them this module
//! still identifies the file and refuses to inflate it — which is the bulk of
//! the win — and tells the agent which binary would unlock more.

use std::path::Path;

/// What kind of media a file is. Deliberately coarse: the serve path differs
/// between "has pictures" and "does not", nothing finer matters here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Audio,
    Video,
}

impl MediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MediaKind::Audio => "audio",
            MediaKind::Video => "video",
        }
    }
}

/// Extensions we recognise. Mirrors the list `disclose::parsing_hint_for`
/// already used to suggest `ffprobe` — same vocabulary, now actually wired.
fn kind_from_ext(ext: &str) -> Option<MediaKind> {
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    match e.as_str() {
        // Audio: lossy, lossless, speech, tracker and playlist-adjacent
        // containers an agent may plausibly hand us.
        "mp3" | "wav" | "wave" | "ogg" | "oga" | "flac" | "m4a" | "m4b" | "aac" | "opus"
        | "amr" | "aiff" | "aif" | "aifc" | "wma" | "alac" | "ape" | "wv" | "mpc" | "ac3"
        | "au" | "snd" | "ra" | "caf" | "spx" | "voc" | "gsm" | "dsf" | "dff" | "mka" | "weba"
        | "3ga" | "mp2" | "mpga" => Some(MediaKind::Audio),
        // Video containers.
        "mp4" | "webm" | "mkv" | "mov" | "avi" | "flv" | "wmv" | "m4v" | "mpg" | "mpeg" | "mpe"
        | "3gp" | "3g2" | "m2ts" | "m2v" | "mxf" | "ogv" | "asf" | "rm" | "rmvb" | "vob"
        | "divx" | "f4v" | "swf" | "y4m" | "qt" | "dv" | "amv" | "roq" | "nsv" => {
            Some(MediaKind::Video)
        }
        // DELIBERATELY ABSENT — extensions that collide with source files our
        // users actually have. `.ts` is TypeScript far more often than it is an
        // MPEG transport stream (measured on this machine: 22 583 `.ts`, ALL
        // TypeScript, none with a 0x47 sync byte), and `.dts` is Device Tree
        // Source in kernel work. Claiming them would route source code into the
        // media path and refuse to read it — a catastrophic false positive.
        // A genuine `.ts`/`.dts` stream is still handled: it reaches the caller
        // as a normal binary, which is strictly better than breaking source.
        //
        // `.mts` belongs in this group and was in the video list above until
        // 2026-08-27. It is AVCHD, and it is ALSO TypeScript's ESM module
        // extension — the sibling of `.cts`, both added to TypeScript long
        // after AVCHD named the container. Measured on this machine: 19 574
        // `.mts` files, ZERO with a 0x47 sync byte. Every one of them came
        // back as `[tokenade:video …]` with an empty transcript, the whole
        // source lost, and the read spent a local whisper run getting there.
        // Unlike `.ts` it does NOT drop to "just a binary": `detect_media`
        // asks the header, because a name this narrow makes the sync byte
        // trustworthy in a way a bare byte-0 check never is.
        _ => None,
    }
}

/// Identify media from a header. Extension first (cheap and usually right),
/// then magic bytes so a file whose name lies — or has no extension — is still
/// caught before the text path can inflate it.
///
/// Container magic cannot always separate audio from video (an `ftyp` MP4 box
/// or a Matroska/Ogg/RIFF container may hold either), so a container-only match
/// is reported as [`MediaKind::Video`]: the serve path is the same, and only
/// `ffprobe` can answer definitively — which it does when present.
pub fn detect_media(header: &[u8], filename: &str) -> Option<MediaKind> {
    // `rsplit('.').next()` yields the WHOLE name when there is no dot, so an
    // extensionless file called `rm`, `dv`, `qt`, `au` or `snd` was classified
    // as media and denied with "reading its bytes as text is meaningless".
    if let Some(ext) = filename.rsplit_once('.').map(|(_, e)| e) {
        if let Some(k) = kind_from_ext(ext) {
            return Some(k);
        }
        // The one extension that is genuinely both. The bare MPEG-TS sync
        // check this function refuses below (every text file starting with
        // "G" opens on 0x47) becomes trustworthy once the NAME has already
        // narrowed the population to `.mts`: a TypeScript module is text, an
        // AVCHD clip is not.
        if ext.eq_ignore_ascii_case("mts")
            && header.first() == Some(&0x47)
            && !crate::textshape::looks_like_text(header)
        {
            return Some(MediaKind::Video);
        }
    }
    if header.len() < 12 {
        return None;
    }
    // Four signatures below are printable ASCII with NOTHING after them to
    // check — `ID3`, `fLaC`, `.snd`, `MAC `, `wvpk`, `MPCK`, `MP+`. Unlike
    // `RIFF`/`FORM`/`ftyp`, which validate a second field and so reject
    // "RIFF the river runs" on their own, these claim any sentence that opens
    // with those letters. `MAC host=127.0.0.1` was routed to local whisper
    // transcription on the shipped 1.1.6 binary for exactly this reason.
    //
    // Every real one of these carries a version, size or block header in the
    // bytes that follow, and those are NUL or non-UTF-8 within the 12 bytes
    // this function is given. So a header that is unambiguously text is not
    // one of them.
    let ascii_lookalike = crate::textshape::looks_like_text(header);
    // ID3-tagged or raw MPEG audio frame sync (0xFF Ex/Fx).
    if (header.starts_with(b"ID3") && !ascii_lookalike)
        || (header[0] == 0xFF && (header[1] & 0xE0) == 0xE0)
    {
        return Some(MediaKind::Audio);
    }
    if header.starts_with(b"fLaC") && !ascii_lookalike {
        return Some(MediaKind::Audio);
    }
    // ISO-BMFF: 4-byte size then 'ftyp'. Covers mp4/m4a/mov/3gp.
    if &header[4..8] == b"ftyp" {
        // `M4A ` / `M4B ` brands are audio-only; everything else may carry video.
        let brand = &header[8..12];
        if brand == b"M4A " || brand == b"M4B " {
            return Some(MediaKind::Audio);
        }
        return Some(MediaKind::Video);
    }
    // Matroska / WebM (EBML), Ogg, and RIFF (avi/wav) containers.
    if header.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(MediaKind::Video);
    }
    // `OggS` is the fifth ASCII signature with nothing after it to check —
    // the byte that follows is the stream structure version, and it is 0 on
    // every Ogg page ever written. Same veto as the group below.
    if header.starts_with(b"OggS") && !ascii_lookalike {
        return Some(MediaKind::Audio);
    }
    if header.starts_with(b"RIFF") {
        return match &header[8..12] {
            b"WAVE" => Some(MediaKind::Audio),
            b"AVI " => Some(MediaKind::Video),
            _ => None,
        };
    }
    // AIFF/AIFC (big-endian IFF), Sun/NeXT au, Monkey's Audio, WavPack,
    // Musepack, FLV, ASF/WMV/WMA, MPEG program/transport streams, RealMedia.
    if header.starts_with(b"FORM") && matches!(&header[8..12], b"AIFF" | b"AIFC") {
        return Some(MediaKind::Audio);
    }
    if (header.starts_with(b".snd")
        || header.starts_with(b"MAC ")
        || header.starts_with(b"wvpk")
        || header.starts_with(b"MPCK")
        || header.starts_with(b"MP+"))
        && !ascii_lookalike
    {
        return Some(MediaKind::Audio);
    }
    if header.starts_with(b"FLV\x01") || header.starts_with(b".RMF") {
        return Some(MediaKind::Video);
    }
    // ASF/WMV/WMA share one GUID; only ffprobe can say which, so report the
    // container-generic kind (same serve path either way).
    if header.starts_with(&[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11]) {
        return Some(MediaKind::Video);
    }
    // MPEG program stream / video ES start codes.
    if header.starts_with(&[0x00, 0x00, 0x01, 0xBA])
        || header.starts_with(&[0x00, 0x00, 0x01, 0xB3])
    {
        return Some(MediaKind::Video);
    }
    // NO bare MPEG-TS sync check here. A transport stream starts with 0x47 —
    // but so does every text file beginning with the letter "G", and a
    // 12-byte header cannot check the 188-byte packet stride that would make
    // the signature trustworthy. Misfiring turns a readable file into
    // "this is video, I won't read it". Not worth it for a format that
    // essentially always arrives with an extension.
    None
}

/// [`detect_media`] for a file on disk: reads only a 12-byte header, never the
/// file. Identifying a file must never mean loading it.
pub fn detect_media_at(path: &Path) -> Option<MediaKind> {
    use std::io::Read;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    // Extension alone settles the common case with no I/O at all.
    if let Some(ext) = name.rsplit_once('.').map(|(_, e)| e) {
        if let Some(k) = kind_from_ext(ext) {
            return Some(k);
        }
    }
    let mut buf = [0u8; 12];
    let mut f = std::fs::File::open(path).ok()?;
    let n = f.read(&mut buf).ok()?;
    detect_media(&buf[..n], name)
}

/// Timeout for an optional-binary probe. Media tooling is not on the critical
/// path: if it does not answer promptly we degrade rather than stall a hook.
const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// Run a command with a timeout, returning stdout on success. `None` when the
/// binary is absent, fails, or overruns — the caller degrades gracefully. This
/// is the whole "optional dependency" contract in one function.
fn run_bounded(bin: &str, args: &[&str]) -> Option<String> {
    run_bounded_for(bin, args, PROBE_TIMEOUT)
}

/// Is an optional media binary usable? Reuses the shared cached PATH lookup —
/// NOT a version probe: `whisper` has no `--version` (it prints usage), so
/// probing reported it missing on a machine where it was installed. "Is it on
/// PATH" is both the real question and cheaper (no spawn at all).
pub fn has_binary(bin: &str) -> bool {
    crate::availability::is_available(bin)
}

/// Compact `ffprobe` summary: what the file IS, in ~30 tokens. `None` when
/// ffprobe is absent or the file is unreadable.
pub fn probe_summary(path: &Path) -> Option<String> {
    let p = path.to_str()?;
    let raw = run_bounded(
        "ffprobe",
        &[
            "-v", "error",
            "-show_entries",
            "format=duration,size,bit_rate,format_long_name:stream=codec_type,codec_name,width,height,channels,sample_rate",
            "-of", "default=noprint_wrappers=1",
            p,
        ],
    )?;
    if raw.trim().is_empty() {
        return None;
    }
    Some(probe_line(&raw))
}

/// Extension of a sidecar subtitle, in the order we prefer them.
const SUBTITLE_EXTS: [&str; 4] = ["srt", "vtt", "ass", "ssa"];

/// A subtitle file sitting next to the media (`talk.mp4` → `talk.srt`).
/// FREE transcript: no ASR, no ffmpeg, exact text. Always worth trying first.
pub fn sidecar_subtitle(path: &Path) -> Option<std::path::PathBuf> {
    for ext in SUBTITLE_EXTS {
        let cand = path.with_extension(ext);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// Embedded subtitle track, extracted with ffmpeg. Free relative to ASR: the
/// text is already in the container, exact and timed. `None` when ffmpeg is
/// absent or the file carries no text track.
pub fn embedded_subtitles(path: &Path) -> Option<String> {
    let p = path.to_str()?;
    let raw = run_bounded(
        "ffmpeg",
        &["-v", "error", "-i", p, "-map", "0:s:0", "-f", "srt", "-"],
    )?;
    let text = subtitle_to_text(&raw);
    (!text.trim().is_empty()).then_some(text)
}

mod asr;
mod documents;
mod ocr;
mod probe;
mod scanned;
mod subtitles;
use asr::whisper_timeout;
pub use asr::{asr_available, cached_transcript, transcribe};
pub use documents::{extract_document, extract_document_with_savings};
pub use ocr::{image_read, ocr_text, ocr_text_cached};
pub(crate) use probe::probe_line;
pub use scanned::ocr_scanned_pdf_pages;
pub use subtitles::subtitle_to_text;

/// [`run_bounded`] with an explicit ceiling (ASR needs minutes, probes need
/// seconds).
pub(crate) fn run_bounded_for(
    bin: &str,
    args: &[&str],
    limit: std::time::Duration,
) -> Option<String> {
    let mut cmd = crate::process_util::internal_command(bin);
    cmd.args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .stdin(std::process::Stdio::null());
    crate::process_util::configure_no_window(&mut cmd);
    // A census of child-process sites listed this one as "bounded by its own
    // timeout, which it applies by killing the child" — true about ITS timeout,
    // and silent about OURS. `whisper_timeout` is minutes-scale, so a SIGKILLed
    // tokenade left an ASR run burning a core for minutes with nobody to read
    // its output. One choke point covers whisper, ffmpeg and ffprobe alike.
    crate::process_util::configure_own_group(&mut cmd);
    crate::process_util::configure_die_with_parent(&mut cmd);
    let mut child = cmd.spawn().ok()?;
    let mut reaper = if !crate::process_util::terminal_owns_the_group() {
        crate::process_util::guard_group_against_our_death(child.id())
    } else {
        None
    };
    // DRAIN stdout on a thread. The previous version polled `try_wait` while
    // leaving the pipe unread: once the child filled the 64 KiB pipe buffer it
    // blocked on `write`, never exited, and we killed it at the timeout.
    // Measured: 40 KB returned in 25 ms, 200 KB deadlocked for the full 10 s.
    // `embedded_subtitles` pipes a whole SRT through ffmpeg — a feature-length
    // subtitle track is 100-200 KB, so the "free exact transcript" NEVER fired
    // on the content it exists for, and cost 10 s each time to not fire.
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = String::new();
        let _ = stdout.read_to_string(&mut buf);
        buf
    });
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if started.elapsed() > limit {
                    let _ = child.kill();
                    // Reap, or every timeout leaves a zombie for the life of
                    // the process.
                    let _ = child.wait();
                    if let Some(r) = reaper.take() {
                        r.stand_down();
                    }
                    let _ = reader.join();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(_) => {
                if let Some(r) = reaper.take() {
                    r.stand_down();
                }
                let _ = reader.join();
                return None;
            }
        }
    };
    // The child is reaped: stand the reaper down BEFORE its pid can be recycled.
    // Dropping it instead would fire `kill(-pgid)` at a group id that no longer
    // belongs to us — the same recycling hazard `stop_forwarding_termination`
    // exists to avoid on the other four sites, and the success path is the one
    // this function takes almost every time.
    if let Some(r) = reaper.take() {
        r.stand_down();
    }
    let out = reader.join().ok()?;
    status.success().then_some(out)
}

/// Cheap identity for a media file: size + mtime + a bounded PREFIX hash.
///
/// The obvious `hash_content(&fs::read(path))` reads the WHOLE file — a 4 GB
/// `.mkv` allocated 4 GB inside a PreToolUse hook (and twice on the CLI
/// `--frames` path), which is exactly the "identifying a file must never mean
/// loading it" rule the header-only detector follows. A 1 MiB prefix plus size
/// and mtime distinguishes any two real media files an agent re-reads, and the
/// worst case of a collision is a reused cache entry for identical content.
pub fn cheap_media_identity(path: &Path) -> Option<String> {
    use std::io::Read;
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut head = vec![0u8; 1024 * 1024];
    let mut f = std::fs::File::open(path).ok()?;
    let n = f.read(&mut head).ok()?;
    head.truncate(n);
    let mut keyed = format!("{}:{}:", meta.len(), mtime).into_bytes();
    keyed.extend_from_slice(&head);
    Some(crate::dedup_ref::hash_content(&keyed))
}

/// Credit for serving a media file: **ZERO saving**, by design.
///
/// The Read-hook path has NO baseline to beat — Claude Code cannot read audio
/// or video at all, so serving a ~100-token summary COSTS more than doing
/// nothing. That is capability, not economy. And the CLI path's old "107k
/// tokens avoided" was OUR OWN inflation bug (lossy UTF-8 decoding of binary):
/// crediting its removal would bill a regression we caused as a win.
///
/// The genuine media saving lives elsewhere and is already counted there: when
/// a transcript exceeds the tout-vs-RAG threshold, `answer_over_blob` serves
/// passages instead of the whole thing — ordinary text, ordinary path.
pub fn plausible_media_credit(_size_bytes: u64, delivered_tokens: usize) -> (usize, usize) {
    (delivered_tokens, delivered_tokens)
}

/// Duration in seconds via ffprobe, for spacing frame samples.
fn probe_duration_secs(path: &Path) -> Option<f64> {
    let p = path.to_str()?;
    let out = run_bounded(
        "ffprobe",
        &[
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
            p,
        ],
    )?;
    out.trim().parse().ok()
}

/// Default ceiling on extracted frames. Each frame the agent Reads costs ~1.5k
/// vision tokens, so 8 frames ≈ 12k — already more than most transcripts.
pub const DEFAULT_MAX_FRAMES: usize = 8;

/// The ffmpeg `-vf` that samples `want` frames evenly over `duration`
/// seconds (4 fps when the duration is unknown or under a second).
/// No LOWER clamp on fps: clamping it up made a 3 h recording sample only
/// its first ~20 minutes while still being labelled "evenly sampled".
fn frame_filter(duration: f64, want: usize) -> String {
    if duration > 1.0 {
        format!(
            "fps={:.6},scale='min(1024,iw)':-2,format=yuvj420p",
            (want as f64 / duration).clamp(0.000_1, 8.0)
        )
    } else {
        "fps=4,scale='min(1024,iw)':-2,format=yuvj420p".to_string()
    }
}

/// Representative frames, sampled EVENLY across the duration then deduplicated
/// by content hash.
///
/// Not ffmpeg's `select='gt(scene,…)'`: measured on a three-cut clip whose cuts
/// genuinely score 0.4, that filter emitted ONE frame — its metric is too
/// content-dependent to build on, and when it under-fires the agent silently
/// loses most of the video. Even sampling gives predictable coverage, and
/// hash-dedup removes exactly the redundancy scene detection was meant to
/// remove: a screencast parked on one slide yields identical JPEGs, which
/// collapse to a single frame.
pub fn extract_scene_frames(
    path: &Path,
    content_hash: &str,
    max_frames: usize,
) -> Option<Vec<std::path::PathBuf>> {
    if !has_binary("ffmpeg") {
        return None;
    }
    let n = max_frames.clamp(1, 32);
    let final_dir = crate::disclose::stash_dir().join(format!("frames-{content_hash}"));
    if let Ok(rd) = std::fs::read_dir(&final_dir) {
        let mut cached: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        if !cached.is_empty() {
            cached.sort();
            cached.truncate(n);
            return Some(cached);
        }
    }
    // Stage into a PRIVATE directory and publish atomically. Writing straight
    // into the shared cache let a concurrent reader observe a half-written
    // frame set and treat it as complete.
    let dir = crate::disclose::stash_dir().join(format!(
        "frames-{content_hash}.staging-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    let p = path.to_str()?;
    let pattern = dir.join("f%03d.jpg");
    let pattern_s = pattern.to_str()?;

    let duration = probe_duration_secs(path).unwrap_or(0.0);
    let want = (n * 3).min(64);
    let vf = frame_filter(duration, want);
    // `format=yuvj420p` is not cosmetic: the mjpeg encoder REFUSES non-full-
    // range YUV ("Error while opening encoder") and ffmpeg still exits 0, so
    // the failure is silent — zero frames, no error.
    let ok = run_bounded_for(
        "ffmpeg",
        &[
            "-v",
            "error",
            "-y",
            "-i",
            p,
            "-vf",
            &vf,
            "-frames:v",
            &want.to_string(),
            pattern_s,
        ],
        whisper_timeout(),
    );
    if ok.is_none() {
        let _ = std::fs::remove_dir_all(&dir);
        return None;
    }
    let mut sampled: Vec<_> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    if sampled.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
        return None;
    }
    sampled.sort();

    // Dedup by content hash: byte-identical frames are the static-slide case,
    // and paying vision tokens for the same picture twice is the waste this
    // whole module exists to prevent.
    let mut seen = std::collections::HashSet::new();
    let mut kept = Vec::new();
    for f in sampled {
        let Ok(bytes) = std::fs::read(&f) else {
            continue;
        };
        if seen.insert(crate::dedup_ref::hash_content(&bytes)) && kept.len() < n {
            kept.push(f);
        } else {
            let _ = std::fs::remove_file(&f);
        }
    }
    if kept.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
        return None;
    }
    // Publish. A rename is atomic within the stash, so a concurrent reader sees
    // either no cache or a complete one. Losing the race is fine: the winner's
    // frames are equivalent (same content hash).
    if std::fs::rename(&dir, &final_dir).is_ok() {
        let mut published: Vec<_> = std::fs::read_dir(&final_dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .collect();
        published.sort();
        published.truncate(n);
        return Some(published);
    }
    let _ = std::fs::remove_dir_all(&dir);
    let mut theirs: Vec<_> = std::fs::read_dir(&final_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    theirs.sort();
    theirs.truncate(n);
    (!theirs.is_empty()).then_some(theirs)
}

/// Which optional binary would unlock more, given what is installed. `None`
/// when nothing is missing. The nudge names ONE next step, not a shopping list.
pub fn install_nudge(kind: MediaKind) -> Option<&'static str> {
    let ffmpeg = has_binary("ffmpeg");
    let ffprobe = has_binary("ffprobe");
    if !ffprobe || !ffmpeg {
        return Some(
            "install `ffmpeg` (ships `ffprobe`) to unlock duration/codecs/tracks and free \
             extraction of any embedded subtitles",
        );
    }
    // ffmpeg present: the remaining gap is speech, and only for media that has any.
    let _ = kind;
    if !has_binary("whisper") && !has_binary("whisper-cli") {
        return Some(
            "install `whisper` (or `whisper.cpp`) to transcribe speech — a transcript is \
             ordinary text you can then question directly",
        );
    }
    None
}

#[cfg(test)]
mod tests;
