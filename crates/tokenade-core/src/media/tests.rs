use super::*;

#[test]
fn detects_media_by_extension_and_magic() {
    // Extension path.
    assert_eq!(detect_media(b"", "talk.mp3"), Some(MediaKind::Audio));
    assert_eq!(detect_media(b"", "clip.MKV"), Some(MediaKind::Video));
    assert_eq!(detect_media(b"", "notes.txt"), None);

    // Magic-byte path — a file whose name lies must still be caught, or the
    // text compactor inflates it (the 107k-token bug this module exists for).
    let mut mp4 = vec![0, 0, 0, 0x20];
    mp4.extend_from_slice(b"ftypisom");
    assert_eq!(detect_media(&mp4, "not-really"), Some(MediaKind::Video));

    let mut m4a = vec![0, 0, 0, 0x20];
    m4a.extend_from_slice(b"ftypM4A ");
    assert_eq!(detect_media(&m4a, "x"), Some(MediaKind::Audio));

    assert_eq!(
        detect_media(b"ID3\x04\x00\x00\x00\x00\x00\x00\x00\x00", "x"),
        Some(MediaKind::Audio)
    );
    // Raw MPEG frame sync (no ID3 tag).
    assert_eq!(
        detect_media(b"\xFF\xFB\x90\x00\x00\x00\x00\x00\x00\x00\x00\x00", "x"),
        Some(MediaKind::Audio)
    );
    assert_eq!(
        detect_media(b"fLaC\x00\x00\x00\x22aaaa", "x"),
        Some(MediaKind::Audio)
    );
    assert_eq!(
        detect_media(b"OggS\x00\x02\x00\x00\x00\x00\x00\x00", "x"),
        Some(MediaKind::Audio)
    );
    assert_eq!(
        detect_media(&[0x1A, 0x45, 0xDF, 0xA3, 1, 2, 3, 4, 5, 6, 7, 8], "x"),
        Some(MediaKind::Video)
    );
    assert_eq!(
        detect_media(b"RIFF\x00\x00\x00\x00WAVE", "x"),
        Some(MediaKind::Audio)
    );
    assert_eq!(
        detect_media(b"RIFF\x00\x00\x00\x00AVI ", "x"),
        Some(MediaKind::Video)
    );

    // Plain text must never be mistaken for media.
    assert_eq!(detect_media(b"hello world, this is text", "x"), None);
}

/// The false positive that would hurt most: our users are developers, and
/// their trees are full of extensions that also name media containers.
/// Routing source code into the media path makes it UNREADABLE — a far
/// worse failure than not recognising an exotic stream.
#[test]
fn source_files_are_never_mistaken_for_media() {
    // `.ts` is TypeScript far more often than MPEG-TS. Measured on a real
    // machine: 22 583 `.ts`, every one TypeScript.
    assert_eq!(detect_media(b"export const x = 1;", "index.d.ts"), None);
    assert_eq!(detect_media(b"import foo from 'bar';", "main.ts"), None);
    // `.dts` is Device Tree Source in kernel work.
    assert_eq!(detect_media(b"/dts-v1/;", "board.dts"), None);
    // A text file starting with "G" (0x47) must not trip an MPEG-TS sync
    // guess — this is why the bare 0x47 magic check does not exist.
    assert_eq!(
        detect_media(b"GET /health HTTP/1.1\r\n\r\n", "access.log"),
        None
    );
    assert_eq!(
        detect_media(b"Group: admins\nMembers: 3\n", "groups.conf"),
        None
    );
}

#[test]
fn subtitle_becomes_readable_timed_text() {
    let srt = "1\n00:00:04,120 --> 00:00:06,900\nWelcome to the meeting.\n\n\
               2\n00:01:12,000 --> 00:01:14,500\nThe migration timed out.\n";
    let text = subtitle_to_text(srt);
    // Cue indices gone, text kept, start timestamps kept (an agent asks
    // "when was X said" and must be able to answer).
    assert!(!text.contains("\n1\n"), "cue index leaked: {text}");
    assert!(text.contains("Welcome to the meeting."));
    assert!(text.contains("The migration timed out."));
    assert!(
        text.contains("00:00:04"),
        "start timestamp must survive: {text}"
    );
    assert!(
        !text.contains("-->"),
        "end timestamps are cost without answers: {text}"
    );
    // A VTT header is noise.
    assert!(!subtitle_to_text("WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHi\n").contains("WEBVTT"));
}

/// Frames are the expensive way to read a video (~1.5k vision tokens each),
/// so the caps and the opt-in are part of the contract, not tuning.
#[test]
fn frame_extraction_is_bounded_and_opt_in() {
    // Absent ffmpeg → None, never a panic or a stall.
    // (When ffmpeg IS present this returns frames; the bound is what we
    // assert, and it holds either way.)
    if let Some(frames) = extract_scene_frames(
        Path::new("/nonexistent-tokenade-media.mp4"),
        "deadbeefcafe",
        4,
    ) {
        assert!(frames.len() <= 4, "the cap must hold");
    }
    // The advertised default stays small enough that reading every frame
    // costs less than a typical transcript.
    const {
        assert!(
            DEFAULT_MAX_FRAMES <= 8,
            "a large default would silently cost ~1.5k tok/frame"
        )
    };
}

/// Regression guard for the accounting incident: a media serve booked
/// `bytes/4` as the avoided cost, so ONE 800 MB video claimed 209 MILLION
/// tokens saved and 136 such rows reached 3.1 BILLION — 99.8 % of the whole
/// ledger, surfacing as "3.1B tokens saved (=46 688 $)". A credit must be
/// bounded by what could actually have been delivered, never by file size.
#[test]
fn a_huge_media_file_cannot_claim_a_huge_saving() {
    // 800 MB of video, ~90 tokens actually delivered.
    let credit = plausible_media_credit(800 * 1024 * 1024, 90);
    let saved = credit.0.saturating_sub(credit.1);
    assert_eq!(
        saved, 0,
        "a media serve has no baseline to beat (Claude Code cannot read media at \
         all) — it is capability, not savings, and must book zero"
    );
    assert!(
        saved < crate::gain::MAX_PLAUSIBLE_ROW_SAVING,
        "a single row must never approach the plausibility ceiling"
    );
    // A small file cannot claim more than it could have cost either.
    let small = plausible_media_credit(1024, 80);
    assert!(small.0 >= small.1, "credit must never be inverted");
}

#[test]
fn a_missing_binary_degrades_instead_of_failing() {
    // The optional-dependency contract: an absent binary is None, never a
    // panic and never a stall.
    assert!(run_bounded("tokenade-no-such-binary-xyz", &["-version"]).is_none());
    assert!(!has_binary("tokenade-no-such-binary-xyz"));
    // A binary with no `--version` flag must still count as present —
    // `whisper` prints usage instead, and a version probe wrongly reported
    // it missing on a machine that had it. Presence on PATH is the test.
    assert!(
        has_binary("sh") || cfg!(windows),
        "a PATH binary must be detected"
    );
}
/// `.mts` is AVCHD and it is also TypeScript's ESM module
/// extension. It sat in the video list, so 19 574 TypeScript files on this
/// machine (ZERO with a 0x47 sync byte) came back as
/// `[tokenade:video …]` with an empty transcript and the source lost.
/// The name narrows the population enough to make the sync byte
/// trustworthy, so the header decides.
#[test]
fn an_mts_typescript_module_is_not_a_video() {
    let src = b"// A TypeScript ESM module.\nimport { x } from \"./y.mjs\";\n";
    assert_eq!(detect_media(src, "mod.mts"), None);
}

#[test]
fn an_mts_avchd_clip_is_still_a_video() {
    let mut pkt = vec![0x47u8, 0x40, 0x00, 0x10];
    pkt.extend(std::iter::repeat_n(0u8, 184));
    assert_eq!(detect_media(&pkt, "clip.mts"), Some(MediaKind::Video));
}

/// The rule needs BOTH halves, and each refuses something the other lets
/// through. A `.mts` opening on the letter "G" — 0x47 — is the exact false
/// positive the bare sync check is refused for further down, and only the
/// text half sees it.
#[test]
fn an_mts_that_merely_starts_with_g_is_not_a_video() {
    assert_eq!(detect_media(b"GET /health HTTP/1.1\r\n", "log.mts"), None);
}

/// And a `.mts` that is binary but carries no transport-stream sync byte is
/// not AVCHD either — a truncated download, a mis-named blob. Only the sync
/// half sees this one: sending it to whisper costs a local transcription
/// run to produce nothing.
#[test]
fn an_mts_binary_that_is_not_a_transport_stream_is_not_a_video() {
    let blob = [
        0x1fu8, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0xed, 0x5b,
    ];
    assert_eq!(detect_media(&blob, "blob.mts"), None);
}

/// Frames are spread over the WHOLE duration — a 3 h recording is not
/// sampled from its first minutes — and the rate stays within ffmpeg's
/// sane bounds; an unknown duration falls back to 4 fps.
#[test]
fn frames_are_sampled_evenly_over_the_whole_duration() {
    assert!(frame_filter(10_800.0, 24).starts_with("fps=0.002222,"));
    assert!(frame_filter(0.5, 24).starts_with("fps=4,"));
    assert!(frame_filter(0.0, 24).starts_with("fps=4,"));
    assert!(frame_filter(2.0, 64).starts_with("fps=8.000000,"));
    assert!(frame_filter(1e9, 1).starts_with("fps=0.000100,"));
    assert!(frame_filter(60.0, 24).ends_with("format=yuvj420p"));
}

/// The whisper model name is interpolated into a cache FILE name: anything
/// but `[A-Za-z0-9._-]` is dropped, an empty result falls back to `base`.
/// The timeout override is read in seconds, a garbage one ignored.
#[test]
fn the_whisper_model_and_timeout_overrides_are_sanitised() {
    let mut env = crate::platform::ScopedEnv::new();
    env.unset("TOKENADE_WHISPER_MODEL")
        .unset("TOKENADE_WHISPER_TIMEOUT_SECS");
    assert_eq!(asr::whisper_model(), "base");
    assert_eq!(whisper_timeout(), std::time::Duration::from_secs(900));
    env.set("TOKENADE_WHISPER_MODEL", "../../tmp/evil small.en");
    assert_eq!(asr::whisper_model(), "....tmpevilsmall.en");
    env.set("TOKENADE_WHISPER_MODEL", "///");
    assert_eq!(asr::whisper_model(), "base");
    env.set("TOKENADE_WHISPER_TIMEOUT_SECS", "42");
    assert_eq!(whisper_timeout(), std::time::Duration::from_secs(42));
    env.set("TOKENADE_WHISPER_TIMEOUT_SECS", "soon");
    assert_eq!(whisper_timeout(), std::time::Duration::from_secs(900));
}

/// A PATH holding only the given fake executables, and a private stash.
/// Holds `ENV_LOCK` (through `ScopedEnv`) for its whole life.
#[cfg(unix)]
struct FakeTools {
    _env: crate::platform::ScopedEnv,
    dir: std::path::PathBuf,
}

#[cfg(unix)]
impl FakeTools {
    fn new(label: &str, tools: &[(&str, &str)]) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "tokenade-fake-tools-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for (name, body) in tools {
            let p = bin.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut env = crate::platform::ScopedEnv::new();
        env.set("PATH", &bin)
            .set("TOKENADE_STASH_DIR", dir.join("stash"))
            .unset("TOKENADE_WHISPER_MODEL");
        crate::availability::refresh_now();
        FakeTools { _env: env, dir }
    }
}

#[cfg(unix)]
impl Drop for FakeTools {
    fn drop(&mut self) {
        crate::availability::refresh_now();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A fake OpenAI `whisper` that writes an `.srt` into `--output_dir`.
#[cfg(unix)]
const FAKE_WHISPER: &str = r#"while [ $# -gt 0 ]; do [ "$1" = "--output_dir" ] && d="$2"; shift; done
printf '1\n00:00:01,000 --> 00:00:02,500\nhello from the fake whisper\n' > "$d/clip.srt""#;

/// The OpenAI CLI's `.srt` becomes the transcript, is cached by content, and
/// the second ask is served from the cache without running whisper again.
#[cfg(unix)]
#[test]
fn a_transcript_is_made_once_and_then_served_from_the_cache() {
    let tools = FakeTools::new("whisper", &[("whisper", FAKE_WHISPER)]);
    assert!(asr_available());
    let media = tools.dir.join("clip.mp3");
    std::fs::write(&media, b"not really audio").unwrap();
    assert_eq!(cached_transcript("h1"), None);
    let text = transcribe(&media, "h1").expect("transcript");
    assert!(text.contains("hello from the fake whisper"), "{text}");
    assert_eq!(cached_transcript("h1").as_deref(), Some(text.as_str()));
    assert!(asr::transcript_cache_path("h1", "base").ends_with("asr-base-h1.txt"));
    // A whisper that now fails is never called: the cache answers.
    std::fs::write(tools.dir.join("bin/whisper"), "#!/bin/sh\nexit 1\n").unwrap();
    assert_eq!(transcribe(&media, "h1").as_deref(), Some(text.as_str()));
}

/// whisper.cpp needs ffmpeg's 16 kHz WAV first; without ffmpeg it is not a
/// backend. A run that fails or writes no speech gives `None`, not an empty
/// transcript.
#[cfg(unix)]
#[test]
fn whisper_cpp_runs_behind_ffmpeg_and_a_silent_run_is_no_transcript() {
    let ffmpeg = r#"for a; do last="$a"; done; : > "$last""#;
    let cli = r#"while [ $# -gt 0 ]; do [ "$1" = "-of" ] && o="$2"; shift; done
printf '1\n00:00:00,000 --> 00:00:01,000\nspoken through whisper.cpp\n' > "$o.srt""#;
    {
        let _t = FakeTools::new("cli-only", &[("whisper-cli", cli)]);
        assert!(!asr_available(), "whisper.cpp without ffmpeg is no backend");
        assert_eq!(
            transcribe(std::path::Path::new("/nonexistent.wav"), "h2"),
            None
        );
    }
    {
        let t = FakeTools::new("cli", &[("whisper-cli", cli), ("ffmpeg", ffmpeg)]);
        assert!(asr_available());
        let media = t.dir.join("talk.mp4");
        std::fs::write(&media, b"x").unwrap();
        let text = transcribe(&media, "h3").expect("transcript");
        assert!(text.contains("spoken through whisper.cpp"), "{text}");
    }
    {
        let t = FakeTools::new("silent", &[("whisper", "exit 0")]);
        let media = t.dir.join("silence.mp3");
        std::fs::write(&media, b"x").unwrap();
        assert_eq!(transcribe(&media, "h4"), None);
        assert_eq!(cached_transcript("h4"), None);
    }
    {
        let t = FakeTools::new("failing", &[("whisper", "exit 3")]);
        let media = t.dir.join("broken.mp3");
        std::fs::write(&media, b"x").unwrap();
        assert_eq!(transcribe(&media, "h5"), None);
    }
}

/// A scanned PDF page is OCR'd when the tools are there, and the savings
/// are those of the text actually served — the OCR text, not the marker.
#[cfg(unix)]
#[test]
fn a_scanned_pdf_page_is_read_by_ocr_and_its_savings_follow_the_served_text() {
    let pdftoppm = r#"for a; do last="$a"; done; printf 'png' > "$last.png""#;
    let tesseract = "printf 'TEXT RECOVERED FROM THE SCAN\\n'";
    let _t = FakeTools::new("ocr", &[("pdftoppm", pdftoppm), ("tesseract", tesseract)]);
    let pdf = crate::docs::tests::make_pdf_opt("q 600 0 0 780 0 0 cm /Im0 Do Q", true);
    let (text, savings) = extract_document_with_savings(&pdf, crate::docs::Format::Pdf);
    assert!(text.contains("TEXT RECOVERED FROM THE SCAN"), "{text}");
    assert!(text.contains("text read by OCR"), "{text}");
    assert_eq!(savings.tokens_after, crate::tokenizer::estimate(&text));
}
