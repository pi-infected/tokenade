//! **Speech to text**: the local whisper backends, their model and time
//! budget, and the transcript cache keyed on content and model.

use super::*;

/// ASR model. `base` is the speed/quality knee for meeting-and-podcast speech;
/// `TOKENADE_WHISPER_MODEL` overrides (`tiny` when speed matters, `small`/
/// `medium` when accuracy does).
pub(super) fn whisper_model() -> String {
    let raw = std::env::var("TOKENADE_WHISPER_MODEL").unwrap_or_else(|_| "base".to_string());
    // SANITIZE: this value is interpolated into a cache FILENAME. Unfiltered,
    // `TOKENADE_WHISPER_MODEL=../../../../tmp/evil` wrote outside the stash —
    // escaping the TTL sweep and voiding the "transcripts cannot accumulate
    // forever" guarantee.
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_' || *c == '-')
        .take(48)
        .collect();
    if clean.is_empty() {
        "base".to_string()
    } else {
        clean
    }
}

/// Wall-clock ceiling for one transcription. Whisper is minutes-scale on long
/// audio, so this is generous — but bounded, because an unbounded child process
/// is how a CLI hangs forever on someone's 3-hour recording.
/// `TOKENADE_WHISPER_TIMEOUT_SECS` overrides.
pub(super) fn whisper_timeout() -> std::time::Duration {
    let secs = std::env::var("TOKENADE_WHISPER_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(900);
    std::time::Duration::from_secs(secs)
}

/// Where a finished transcript is cached, keyed by CONTENT hash + model.
/// Transcribing is the expensive step; asking the transcript questions is not.
/// Caching by content (not path) means a renamed or copied file is free, and a
/// re-edited one correctly misses.
pub(super) fn transcript_cache_path(content_hash: &str, model: &str) -> std::path::PathBuf {
    crate::disclose::stash_dir().join(format!("asr-{model}-{content_hash}.txt"))
}

/// A cached transcript for this exact content, if we already made one.
pub fn cached_transcript(content_hash: &str) -> Option<String> {
    let p = transcript_cache_path(content_hash, &whisper_model());
    let text = std::fs::read_to_string(p).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

/// Is any ASR backend usable?
pub fn asr_available() -> bool {
    has_binary("whisper") || (has_binary("whisper-cli") && has_binary("ffmpeg"))
}

/// Transcribe speech to timestamped text with a LOCAL whisper. Returns `None`
/// when no backend is installed, the media carries no speech, or the run
/// overruns [`whisper_timeout`].
///
/// Deliberately explicit: this is never called from a hook. Transcription is
/// minutes-scale and hooks have hard timeouts — a hook that shells out to ASR
/// is a hung session. It runs on the CLI path, where the agent asked for it,
/// and the result is cached so every later question is free.
pub fn transcribe(path: &Path, content_hash: &str) -> Option<String> {
    if let Some(hit) = cached_transcript(content_hash) {
        return Some(hit);
    }
    let model = whisper_model();
    // Per-PROCESS scratch dir. Keying it on the content hash alone made
    // concurrent readers of the same file collide: three simultaneous reads
    // produced ONE transcript, because each finished run `remove_dir_all`s the
    // directory the others are still writing into. The CACHE stays keyed on
    // content (that is the point); only the scratch space is private.
    let tmp = std::env::temp_dir().join(format!(
        "tokenade-asr-{content_hash}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&tmp).ok()?;
    let p = path.to_str()?;
    let out_dir = tmp.to_str()?;

    // OpenAI whisper CLI reads video directly (it shells to ffmpeg itself) and
    // writes <stem>.srt into --output_dir. Preferred: one call, timestamps
    // included.
    // Every early return below must clean the scratch dir, or a corrupt file /
    // non-UTF-8 path leaves hundreds of MB of 16 kHz PCM in /tmp forever (/tmp
    // is NOT covered by the stash TTL sweep). A tiny guard beats remembering.
    struct Scrub<'a>(&'a std::path::Path);
    impl Drop for Scrub<'_> {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.0);
        }
    }
    let _scrub = Scrub(&tmp);
    let produced = if has_binary("whisper") {
        run_bounded_for(
            "whisper",
            &[
                p,
                "--model",
                &model,
                "--output_format",
                "srt",
                "--output_dir",
                out_dir,
                "--verbose",
                "False",
            ],
            whisper_timeout(),
        )
        .is_some()
    } else if has_binary("whisper-cli") && has_binary("ffmpeg") {
        // whisper.cpp wants 16 kHz mono PCM; ffmpeg makes it.
        let wav = tmp.join("audio.wav");
        let wav_s = wav.to_str()?;
        run_bounded_for(
            "ffmpeg",
            &[
                "-v", "error", "-y", "-i", p, "-ar", "16000", "-ac", "1", wav_s,
            ],
            whisper_timeout(),
        )?;
        run_bounded_for(
            "whisper-cli",
            &["-f", wav_s, "-osrt", "-of", tmp.join("out").to_str()?],
            whisper_timeout(),
        )
        .is_some()
    } else {
        return None;
    };
    if !produced {
        let _ = std::fs::remove_dir_all(&tmp);
        return None;
    }

    // Collect whichever .srt/.txt the backend wrote.
    let mut text = String::new();
    if let Ok(entries) = std::fs::read_dir(&tmp) {
        for e in entries.flatten() {
            let ep = e.path();
            let is_out = ep
                .extension()
                .and_then(|x| x.to_str())
                .map(|x| x == "srt" || x == "txt")
                .unwrap_or(false);
            if is_out {
                if let Ok(raw) = std::fs::read_to_string(&ep) {
                    text.push_str(&subtitle_to_text(&raw));
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    if text.trim().is_empty() {
        return None;
    }
    // Cache in the stash dir, which the TTL sweep already reclaims — a
    // transcript must not become the next thing that accumulates forever.
    let cache = transcript_cache_path(content_hash, &model);
    if let Some(parent) = cache.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // Atomic: `cached_transcript` trusts the file for existing, so a write cut
    // short would be served as the whole transcript from then on.
    let _ = crate::platform::write_atomic_600(&cache, text.as_bytes());
    Some(text)
}
