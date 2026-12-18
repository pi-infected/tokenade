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
