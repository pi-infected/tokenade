//! `tokenade execute`: the interpreter list and the flags that shape one run.
use super::*;

/// A PATH holding only `sh`: deterministic interpreter set, and no `bwrap`.
/// Unix-only, like the tests that call it.
#[cfg(unix)]
fn path_with_only_sh(h: &TempHome) -> PathBuf {
    let bin = h.path().join("only-sh");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink("/bin/sh", bin.join("sh")).unwrap();
    bin
}

#[cfg(unix)]
#[test]
fn exec_list_names_the_interpreters_found_on_path() {
    let h = TempHome::new("exec-list");
    let bin = path_with_only_sh(&h);
    let path = bin.to_string_lossy().into_owned();
    let (out, err, code) = run_with_env(&["exec", "--list"], h.path(), &[("PATH", &path)]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.starts_with("Available interpreters:"), "stdout:\n{out}");
    assert!(out.contains("sh "), "sh is on PATH:\n{out}");
    assert!(
        !out.contains("python"),
        "python is not on this PATH:\n{out}"
    );

    let (out, err, code) =
        run_with_env(&["exec", "--list", "--json"], h.path(), &[("PATH", &path)]);
    assert_eq!(code, 0, "{out}\n{err}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("--json prints JSON");
    assert_eq!(v["count"], 1, "{v}");
    assert_eq!(v["available"][0]["name"], "sh", "{v}");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn exec_list_on_an_empty_path_says_what_to_install() {
    let h = TempHome::new("exec-list-empty");
    let empty = h.path().join("empty-bin");
    std::fs::create_dir_all(&empty).unwrap();
    let (out, err, code) = run_with_env(
        &["exec", "--list"],
        h.path(),
        &[("PATH", empty.to_str().unwrap())],
    );
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        out.contains("No supported interpreters found on PATH."),
        "{out}"
    );
    assert!(
        out.contains("Install one of:") && out.contains("python"),
        "{out}"
    );
}

#[test]
fn exec_rejects_a_non_numeric_timeout_or_cap_with_a_usage_error() {
    let h = TempHome::new("exec-bad-numbers");
    for (flag, val, msg) in [
        (
            "--timeout",
            "abc",
            "--timeout 'abc' is not a non-negative integer",
        ),
        ("--cap", "5MB", "--cap '5MB' is not a non-negative integer"),
    ] {
        let (out, err, code) = run(
            &["exec", "--lang", "sh", "--script", "echo ran", flag, val],
            h.path(),
        );
        assert_eq!(code, 2, "{flag} {val}:\n{out}\n{err}");
        assert!(err.contains(msg), "{flag} {val} stderr:\n{err}");
        assert!(!out.contains("ran"), "the script must not run:\n{out}");
    }
}

#[test]
fn exec_cwd_must_be_an_existing_directory_and_is_where_the_script_runs() {
    let h = TempHome::new("exec-cwd");
    let missing = h.path().join("nope");
    let (out, err, code) = run(
        &[
            "exec",
            "--lang",
            "sh",
            "--script",
            "pwd",
            "--cwd",
            missing.to_str().unwrap(),
        ],
        h.path(),
    );
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(err.contains("cwd does not exist"), "stderr:\n{err}");

    let dir = h.path().join("work-here");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("marker-file.txt"), "x").unwrap();
    let (out, err, code) = run(
        &[
            "exec",
            "--lang",
            "sh",
            "--script",
            "ls",
            "--cwd",
            dir.to_str().unwrap(),
        ],
        h.path(),
    );
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        out.contains("marker-file.txt"),
        "the script ran in --cwd:\n{out}"
    );
}

#[test]
fn exec_no_redact_lets_a_secret_through_that_is_redacted_by_default() {
    let h = TempHome::new("exec-no-redact");
    let secret = "hunter2CorrectHorseBatteryStaple";
    let script = format!("echo DB_PASSWORD={secret}");
    let (out, err, code) = run(&["exec", "--lang", "sh", "--script", &script], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(!out.contains(secret), "redacted by default:\n{out}");

    let (out, err, code) = run(
        &["exec", "--lang", "sh", "--script", &script, "--no-redact"],
        h.path(),
    );
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains(secret), "--no-redact keeps it:\n{out}");
}

/// Without `bwrap`, a sandboxed run is refused rather than run unconfined —
/// whether the sandbox was asked for by flag or by environment.
#[cfg(unix)]
#[test]
fn exec_sandbox_without_bubblewrap_refuses_to_run() {
    let h = TempHome::new("exec-sandbox-refused");
    let bin = path_with_only_sh(&h);
    let path = bin.to_string_lossy().into_owned();
    let runs: [(&[&str], &[(&str, &str)]); 2] = [
        (&["--sandbox"], &[]),
        (&[], &[("TOKENADE_EXEC_SANDBOX", "1")]),
    ];
    for (extra, env) in runs {
        let mut args = vec!["exec", "--lang", "sh", "--script", "echo ran"];
        args.extend_from_slice(extra);
        let mut envs = vec![("PATH", path.as_str())];
        envs.extend_from_slice(env);
        let (out, err, code) = run_with_env(&args, h.path(), &envs);
        assert_eq!(code, 127, "{extra:?} {env:?}:\n{out}\n{err}");
        assert!(
            err.contains("bubblewrap"),
            "{extra:?} {env:?} stderr:\n{err}"
        );
        assert!(!out.contains("ran"), "the script must not run:\n{out}");
    }
}

/// The interface names of the reader's network namespace.
#[cfg(target_os = "linux")]
const NET_IFACES: &str = "tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' '";

/// The reader's network namespace, as `net:[inode]`.
#[cfg(target_os = "linux")]
const NET_NS: &str = "readlink /proc/self/ns/net";

/// Inside the sandbox the network is cut unless `--sandbox-net` (or its env
/// twin) keeps it: only the loopback interface is visible without it.
#[cfg(target_os = "linux")]
#[test]
fn exec_sandbox_net_keeps_the_host_network_interfaces() {
    let probe = Command::new("bwrap")
        .args(["--ro-bind", "/", "/", "--unshare-net", "--", "true"])
        .output();
    if !probe.is_ok_and(|o| o.status.success()) {
        eprintln!("bwrap cannot run here (no user namespaces): nothing to measure");
        return;
    }
    let h = TempHome::new("exec-sandbox-net");
    let ls = ["exec", "--lang", "sh", "--script", NET_IFACES, "--sandbox"];
    let (cut, err, code) = run(&ls, h.path());
    assert_eq!(code, 0, "{cut}\n{err}");
    assert_eq!(cut.split_whitespace().collect::<Vec<_>>(), ["lo"], "{cut}");

    // "Keeps the host network" means the same network namespace. Comparing
    // interface lists instead raced with anything else on the machine: a
    // container started between the two reads added a `veth` to one list only.
    let host_ns = std::fs::read_link("/proc/self/ns/net").unwrap();
    let host_ns = host_ns.to_string_lossy();
    let ns = ["exec", "--lang", "sh", "--script", NET_NS, "--sandbox"];
    let (cut_ns, err, code) = run(&ns, h.path());
    assert_eq!(code, 0, "{cut_ns}\n{err}");
    assert_ne!(
        cut_ns.trim(),
        host_ns,
        "without the flag the sandbox has its own network"
    );
    for (extra, env) in [
        (Some("--sandbox-net"), None),
        (None, Some(("TOKENADE_EXEC_SANDBOX_NET", "1"))),
    ] {
        let mut args = ns.to_vec();
        args.extend(extra);
        let envs: Vec<(&str, &str)> = env.into_iter().collect();
        let (kept, err, code) = run_with_env(&args, h.path(), &envs);
        assert_eq!(code, 0, "{kept}\n{err}");
        assert_eq!(kept.trim(), host_ns, "{extra:?} {env:?}");
    }
}

/// A stray positional word is not a flag: it is not refused as an unknown one.
#[test]
fn exec_does_not_mistake_a_stray_word_for_an_unknown_flag() {
    let h = TempHome::new("exec-stray-word");
    let (out, err, code) = run(
        &["exec", "--lang", "sh", "--script", "echo ran", "stray-word"],
        h.path(),
    );
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("ran"), "{out}");
    assert!(!err.contains("unknown flag"), "{err}");
}
