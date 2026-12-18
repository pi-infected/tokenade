//! `tokenade read`: its help page, the flags peeled off before the path, and
//! what it does with input that is not plain text (pipes, binaries, images,
//! media) or that already carries a recovery pointer.
use super::*;

/// `run` with extra environment and bytes on stdin.
fn run_env_stdin(
    args: &[&str],
    home: &Path,
    envs: &[(&str, &str)],
    stdin: &[u8],
) -> (String, String, i32) {
    let mut c = Command::new(binary());
    c.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let cmd = e2e_env(&mut c, home);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("spawn tokenade");
    child.stdin.as_mut().unwrap().write_all(stdin).unwrap();
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

/// A PATH with nothing on it: no OCR, no ASR, no ffprobe — deterministic.
fn bare_path(h: &TempHome) -> String {
    let d = h.path().join("bare-bin");
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

/// The 1x1 transparent PNG.
const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

#[test]
fn read_help_documents_the_source_code_rule() {
    let h = TempHome::new("read-help");
    let (out, err, code) = run(&["read", "--help"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("SOURCE CODE:"), "stdout:\n{out}");
    assert!(out.contains("TOKENADE_NO_CODE_STRIP=1"), "stdout:\n{out}");
    assert!(
        out.contains("source-code extension → source code"),
        "the detection order names source code first:\n{out}"
    );
}

#[test]
fn read_refuses_a_value_flag_given_without_its_value() {
    let h = TempHome::new("read-missing-values");
    for (flag, msg) in [
        ("--cmd", "--cmd requires a value"),
        ("--lines", "--lines requires a value"),
    ] {
        let (out, err, code) = run(&["read", flag], h.path());
        assert_eq!(code, 2, "{flag}:\n{out}\n{err}");
        assert!(err.contains(msg), "{flag} stderr:\n{err}");
    }
}

/// `--frames` takes an optional count: a number after it is consumed, a path
/// after it is not — in both cases the path is still the one read.
#[test]
fn read_frames_takes_an_optional_count_and_leaves_the_path_alone() {
    let h = TempHome::new("read-frames");
    let f = h.path().join("notes.txt");
    std::fs::write(&f, "frames flag must not eat this line\n").unwrap();
    let p = f.to_str().unwrap();
    for args in [
        vec!["read", "--frames", p],
        vec!["read", "--frames", "2", p],
    ] {
        let (out, err, code) = run(&args, h.path());
        assert_eq!(code, 0, "{args:?}:\n{out}\n{err}");
        assert!(
            out.contains("frames flag must not eat this line"),
            "{args:?}:\n{out}"
        );
    }
}

#[cfg(unix)]
#[test]
fn read_names_binary_bytes_arriving_through_a_named_pipe() {
    let h = TempHome::new("read-pipe-binary");
    let (out, err, code) = run_with_stdin_bytes(&["read", "/dev/stdin"], h.path(), PNG_1X1);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        out.starts_with("[tokenade:png]"),
        "named, not printed:\n{out}"
    );
    assert!(!out.contains("IHDR"), "no raw bytes:\n{out}");
}

#[cfg(unix)]
#[test]
fn read_of_an_empty_named_pipe_prints_nothing_and_succeeds() {
    let h = TempHome::new("read-pipe-empty");
    let (out, err, code) = run_with_stdin_bytes(&["read", "/dev/stdin"], h.path(), b"");
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.trim().is_empty(), "{out}");
}

/// A file with an image extension whose content is not an image is still not
/// printed: it is named, with its size and where it is.
#[test]
fn read_does_not_print_a_file_named_as_an_image() {
    let h = TempHome::new("read-fake-png");
    let f = h.path().join("fake.png");
    std::fs::write(&f, "hello, I am not an image\n").unwrap();
    let path = bare_path(&h);
    let (out, err, code) = run_env_stdin(
        &["read", f.to_str().unwrap()],
        h.path(),
        &[("PATH", &path)],
        b"",
    );
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        out.contains("not shown — this file is not text. It is at"),
        "{out}"
    );
    assert!(!out.contains("I am not an image"), "{out}");
}

#[cfg(unix)]
#[test]
fn read_of_an_unreadable_image_fails_with_the_os_error() {
    use std::os::unix::fs::PermissionsExt;
    let h = TempHome::new("read-locked-png");
    let f = h.path().join("locked.png");
    std::fs::write(&f, PNG_1X1).unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&f).is_ok() {
        // Root reads through any mode: there is no unreadable file to test.
        return;
    }
    let path = bare_path(&h);
    let (out, err, code) = run_env_stdin(
        &["read", f.to_str().unwrap()],
        h.path(),
        &[("PATH", &path)],
        b"",
    );
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(code, 1, "{out}\n{err}");
    assert!(err.contains("Permission denied"), "{err}");
}

/// An image whose text was already recognised is served as that text — from
/// the OCR cache, so no recogniser has to be installed.
#[test]
fn read_serves_the_recognised_text_of_an_image() {
    let h = TempHome::new("read-ocr-cached");
    let f = h.path().join("scan.png");
    std::fs::write(&f, PNG_1X1).unwrap();
    let stash = h.path().join("stash");
    std::fs::create_dir_all(&stash).unwrap();
    let id = tokenade_core::media::cheap_media_identity(&f).unwrap();
    std::fs::write(
        stash.join(format!("ocr-eng-{id}.txt")),
        "INVOICE 42 TOTAL 99 EUR",
    )
    .unwrap();
    let path = bare_path(&h);
    let envs = [
        ("PATH", path.as_str()),
        ("TOKENADE_STASH_DIR", stash.to_str().unwrap()),
        ("TOKENADE_OCR_LANG", "eng"),
    ];
    let (out, err, code) = run_env_stdin(&["read", f.to_str().unwrap()], h.path(), &envs, b"");
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("text read by OCR"), "{out}");
    assert!(out.contains("INVOICE 42 TOTAL 99 EUR"), "{out}");
}

/// Media goes to the media reader: a sidecar subtitle file is its transcript.
#[test]
fn read_hands_an_audio_file_to_the_media_reader() {
    let h = TempHome::new("read-media");
    let f = h.path().join("clip.mp3");
    std::fs::write(&f, "not really audio").unwrap();
    std::fs::write(
        h.path().join("clip.srt"),
        "1\n00:00:00,000 --> 00:00:02,000\nhello from the sidecar subtitles\n",
    )
    .unwrap();
    let path = bare_path(&h);
    let (out, err, code) = run_env_stdin(
        &["read", f.to_str().unwrap()],
        h.path(),
        &[("PATH", &path)],
        b"",
    );
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.starts_with("[tokenade:audio"), "{out}");
    assert!(out.contains("hello from the sidecar subtitles"), "{out}");
}

/// Re-delivered bytes fold to a `§ref` pointer — but bytes that already carry
/// one are delivered whole: a pointer to a pointer buys nothing.
#[test]
fn read_never_folds_a_delivery_that_already_carries_a_ref() {
    let h = TempHome::new("read-ref-in-content");
    let body: String = (0..300)
        .map(|i| format!("line {i} of a plain file with some words\n"))
        .collect();
    let plain = h.path().join("plain.txt");
    let refd = h.path().join("refd.txt");
    std::fs::write(&plain, &body).unwrap();
    std::fs::write(&refd, format!("see §ref:0123456789ab§ earlier\n{body}")).unwrap();
    let read = |p: &Path| {
        run_with_session(
            &["read", p.to_str().unwrap()],
            h.path(),
            "sess-ref-in-content",
        )
    };
    let _ = read(&plain);
    let (again, _, _) = read(&plain);
    assert!(
        again.starts_with("§ref:"),
        "control: a re-delivery folds:\n{again}"
    );
    let _ = read(&refd);
    let (again, err, code) = read(&refd);
    assert_eq!(code, 0, "{again}\n{err}");
    assert!(
        again.contains("line 299 of a plain file"),
        "delivered whole:\n{again}"
    );
}

/// A command named with `--cmd` picks its compactor even for an output too
/// small for the saving to be worth a ledger row.
#[test]
fn read_cmd_hint_compacts_even_a_tiny_output() {
    let h = TempHome::new("read-cmd-tiny");
    let (out, err, code) = run_with_stdin(
        &["read", "-", "--cmd", "git status"],
        h.path(),
        "nothing to commit, working tree clean\n",
    );
    assert_eq!(code, 0, "{out}\n{err}");
    assert_eq!(out.trim(), "clean working tree", "{out}");
}
