//! The automatic-update choice (updater/CDC.md, item 405): the install flags
//! that answer the question for the user, and `tokenade upgrade --on/--off`
//! that change the answer later.
use super::*;

const ON: &str = "auto-update-on";
const OFF: &str = "auto-update-off";

/// A HOME with an agent in it, or install stops before its last step.
fn home_with_agent(label: &str) -> TempHome {
    let h = TempHome::new(label);
    std::fs::create_dir_all(h.path().join(".claude")).unwrap();
    h
}

fn state(h: &TempHome) -> PathBuf {
    h.path().join(".tokenade")
}

/// Make recording a choice fail: a DIRECTORY where the `off` marker goes can
/// be neither written as a file nor removed as one.
fn block_off_marker(h: &TempHome) {
    std::fs::create_dir_all(state(h).join(OFF).join("x")).unwrap();
}

#[test]
fn install_refuses_both_auto_update_flags_and_writes_nothing() {
    let h = home_with_agent("au-both");
    let (out, err, code) = run(&["install", "--auto-update", "--no-auto-update"], h.path());
    assert_eq!(
        code, 2,
        "contradictory flags are a usage error:\n{out}\n{err}"
    );
    assert!(err.contains("contradict each other"), "stderr:\n{err}");
    assert!(
        !state(&h).join(ON).exists() && !state(&h).join(OFF).exists(),
        "a refused install records no choice"
    );
    assert!(
        !h.path().join(".claude").join("settings.json").exists(),
        "a refused install wires nothing"
    );
}

#[test]
fn install_with_auto_update_records_on_and_says_how_to_turn_it_off() {
    let h = home_with_agent("au-on");
    let (out, err, code) = run(&["install", "--auto-update"], h.path());
    assert_eq!(code, 0, "install failed:\n{out}\n{err}");
    assert!(out.contains("✓ Automatic updates on."), "stdout:\n{out}");
    assert!(state(&h).join(ON).is_file(), "the `on` answer is recorded");
    assert!(!state(&h).join(OFF).exists());

    // The next bare install keeps the answer and does not repeat it.
    let (out2, err2, code2) = run(&["install"], h.path());
    assert_eq!(code2, 0, "re-install failed:\n{out2}\n{err2}");
    assert!(
        !out2.contains("Automatic updates on") && !out2.contains("updates itself daily"),
        "an answer already given is not announced again:\n{out2}"
    );
    assert!(state(&h).join(ON).is_file());
}

#[test]
fn install_with_no_auto_update_records_off_and_says_how_to_update_by_hand() {
    let h = home_with_agent("au-off");
    let (out, err, code) = run(&["install", "--no-auto-update"], h.path());
    assert_eq!(code, 0, "install failed:\n{out}\n{err}");
    assert!(out.contains("✓ Automatic updates off."), "stdout:\n{out}");
    assert!(out.contains("tokenade upgrade --on"), "stdout:\n{out}");
    assert!(
        state(&h).join(OFF).is_file(),
        "the `off` answer is recorded"
    );
    assert!(!state(&h).join(ON).exists());
}

#[test]
fn install_warns_when_the_auto_update_choice_cannot_be_recorded() {
    let h = home_with_agent("au-unwritable");
    block_off_marker(&h);
    let (out, err, code) = run(&["install", "--no-auto-update"], h.path());
    assert_eq!(code, 0, "the install itself succeeded:\n{out}\n{err}");
    assert!(
        err.contains("could not record the automatic-update choice"),
        "the failure is said, not swallowed:\n{err}"
    );
}

#[test]
fn upgrade_off_then_on_flips_the_recorded_choice_and_says_so() {
    let h = TempHome::new("upgrade-on-off");
    let (out, err, code) = run(&["upgrade", "--off"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("✓ Auto-update disabled."), "stdout:\n{out}");
    assert!(state(&h).join(OFF).is_file());

    let (out, err, code) = run(&["upgrade", "--on"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("✓ Auto-update re-enabled."), "stdout:\n{out}");
    assert!(state(&h).join(ON).is_file() && !state(&h).join(OFF).exists());

    let (out, err, code) = run(&["upgrade", "--on"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        out.contains("⊙ Auto-update was already enabled."),
        "a no-op says it was one:\n{out}"
    );
}

#[test]
fn upgrade_on_and_off_fail_with_exit_1_when_the_choice_cannot_be_recorded() {
    let h = TempHome::new("upgrade-unwritable");
    block_off_marker(&h);
    for flag in ["--off", "--on"] {
        let (out, err, code) = run(&["upgrade", flag], h.path());
        assert_eq!(code, 1, "upgrade {flag}:\n{out}\n{err}");
        assert!(
            err.contains("✗ Could not record the choice"),
            "upgrade {flag} stderr:\n{err}"
        );
    }
}

#[cfg(target_os = "linux")]
const QUESTION: &str = "Keep Tokenade up to date automatically? [Y/n]";

/// `tokenade install` in a real terminal (util-linux `script` gives it one):
/// waits for the question, types `answer`, and returns what the run printed.
/// `None` when the host has no `script`, so the test says so instead of failing.
#[cfg(target_os = "linux")]
fn install_answering(h: &TempHome, answer: &str) -> Option<String> {
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};
    if Command::new("script").arg("--version").output().is_err() {
        return None;
    }
    let mut cmd = Command::new("script");
    cmd.args([
        "-qfec",
        &format!("'{}' install", binary().display()),
        "/dev/null",
    ]);
    e2e_env(&mut cmd, h.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn script");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut out = child.stdout.take().unwrap();
    let sink = Arc::clone(&seen);
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = out.read(&mut buf) {
            if n == 0 {
                break;
            }
            sink.lock().unwrap().extend_from_slice(&buf[..n]);
        }
    });
    // Typed only once the question is on screen: input sent earlier does not
    // reach it. Any other question on the way (a host tool that overlaps with
    // Tokenade, say) is declined, so the run stays on its own path.
    let mut stdin = child.stdin.take().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
    let mut answered = 0;
    let status = loop {
        if let Some(st) = child.try_wait().unwrap() {
            break st;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            panic!(
                "install never finished:\n{}",
                String::from_utf8_lossy(&seen.lock().unwrap())
            );
        }
        let text = String::from_utf8_lossy(&seen.lock().unwrap()).into_owned();
        let prompts = text.matches("[Y/n]").count();
        if prompts > answered {
            answered = prompts;
            let reply = if text.trim_end().ends_with(QUESTION) {
                answer
            } else {
                "n"
            };
            stdin.write_all(format!("{reply}\n").as_bytes()).unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    drop(stdin);
    reader.join().unwrap();
    let text = String::from_utf8_lossy(&seen.lock().unwrap()).into_owned();
    assert!(status.success(), "install failed:\n{text}");
    Some(text)
}

// qcheck-test: family=behavioral item=405 covers=updater/2
/// The question itself, in a terminal, with the three answers a person gives:
/// empty and `y` keep updates on, `n` turns them off; each run says so.
#[cfg(target_os = "linux")]
#[test]
fn install_in_a_terminal_asks_once_and_records_each_answer() {
    for (answer, marker, said) in [
        ("", ON, "Automatic updates on"),
        ("y", ON, "Automatic updates on"),
        ("n", OFF, "Automatic updates off"),
    ] {
        let h = home_with_agent("auto-update-tty");
        let Some(text) = install_answering(&h, answer) else {
            eprintln!("no `script` on this host: terminal question not exercised");
            return;
        };
        assert_eq!(text.matches(QUESTION).count(), 1, "asked once:\n{text}");
        assert!(
            state(&h).join(marker).exists(),
            "answer `{answer}` must record {marker}:\n{text}"
        );
        assert!(
            text.contains(said),
            "answer `{answer}` must be confirmed:\n{text}"
        );
        // Answered: a second install in a terminal asks nothing.
        let mut cmd = Command::new("script");
        cmd.args([
            "-qfec",
            &format!("'{}' install", binary().display()),
            "/dev/null",
        ]);
        let again = e2e_env(&mut cmd, h.path())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let again = String::from_utf8_lossy(&again.stdout);
        assert!(!again.contains(QUESTION), "asked a second time:\n{again}");
    }
}
