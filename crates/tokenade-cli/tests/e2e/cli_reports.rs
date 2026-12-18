//! Commands that report or write a file for the user: `scan-savings`,
//! `llm-proxy autostart`, and the nudge `wrap` gives for a command no
//! compactor knows.
use super::*;

fn big_tool_result_line(id: &str, words: usize) -> String {
    serde_json::json!({"type": "user", "message": {"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": id, "content": "word ".repeat(words)}
    ]}})
    .to_string()
}

#[test]
fn scan_savings_lists_projects_by_foldable_tokens_largest_first() {
    let h = TempHome::new("scan-savings-order");
    let projects = h.path().join(".claude").join("projects");
    for (name, lines) in [("-proj-a-small", 1), ("-proj-b-big", 3), ("-proj-c-mid", 2)] {
        let dir = projects.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let body: String = (0..lines)
            .map(|i| big_tool_result_line(&format!("t{i}"), 3000) + "\n")
            .collect();
        std::fs::write(dir.join("s.jsonl"), body).unwrap();
    }
    let (out, err, code) = run(&["scan-savings", "--json"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("--json prints JSON");
    let names: Vec<&str> = v["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["project"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["-proj-b-big", "-proj-c-mid", "-proj-a-small"],
        "{v}"
    );
}

/// The unit file is written under the user's HOME and its removal is undone
/// by `--remove`, which prints the supervisor commands instead of running
/// them; a second `--remove` says there is nothing left.
#[cfg(target_os = "linux")]
#[test]
fn llm_proxy_autostart_writes_then_removes_its_unit_file() {
    let h = TempHome::new("llm-proxy-autostart");
    let (out, err, code) = run(
        &[
            "llm-proxy",
            "autostart",
            "--upstream",
            "https://api.example.com",
        ],
        h.path(),
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let unit = out
        .lines()
        .find_map(|l| l.strip_prefix("wrote "))
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("no unit path printed:\n{out}"));
    assert!(
        unit.starts_with(h.path()),
        "the unit stays under HOME: {}",
        unit.display()
    );
    assert!(unit.is_file());
    assert!(out.contains("run these to make it start at boot:"), "{out}");

    let (out, err, code) = run(&["llm-proxy", "autostart", "--remove"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("stop it first:"), "{out}");
    assert!(out.contains("systemctl --user disable --now"), "{out}");
    assert!(out.contains("removed "), "{out}");
    assert!(!unit.exists());

    let (out, err, code) = run(&["llm-proxy", "autostart", "--remove"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("no unit at "), "{out}");
}

/// A command no compactor knows, run five times with output the generic pass
/// cannot shrink by half, earns one suggestion to write a compactor. Each run
/// also clears counters older than a day.
#[cfg(unix)]
#[test]
fn wrap_suggests_a_compactor_for_a_repeated_uncovered_command() {
    use std::os::unix::fs::PermissionsExt;
    let h = TempHome::new("wrap-compactor-nudge");
    let bin = h.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    // Prose: no template, no repetition the generic pass could fold.
    let words = [
        "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india",
        "juliet", "kilo", "lima", "river", "stone", "cloud", "ember", "maple", "quartz",
    ];
    let mut seed = 7u32;
    let mut prose = String::new();
    for _ in 0..120 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let n = 4 + (seed >> 16) as usize % 18;
        for _ in 0..n {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            prose.push_str(words[(seed >> 16) as usize % words.len()]);
            prose.push(' ');
        }
        prose.push_str(".\n");
    }
    let text = h.path().join("prose.txt");
    std::fs::write(&text, &prose).unwrap();
    let tool = bin.join("mytool");
    std::fs::write(&tool, format!("#!/bin/sh\ncat '{}'\n", text.display())).unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();

    let stats = h.path().join(".tokenade").join("cmdstats");
    std::fs::create_dir_all(&stats).unwrap();
    let stale = stats.join("oldcmd.count");
    std::fs::write(&stale, "3").unwrap();
    let two_days_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400);
    std::fs::File::options()
        .write(true)
        .open(&stale)
        .unwrap()
        .set_modified(two_days_ago)
        .unwrap();

    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut nudges = Vec::new();
    for _ in 0..5 {
        let (out, err, code) = run_with_env(&["wrap", "mytool"], h.path(), &[("PATH", &path)]);
        assert_eq!(code, 0, "{out}\n{err}");
        nudges.push(format!("{out}{err}").contains("tokenade add-compactor"));
    }
    assert!(!stale.exists(), "a counter past the window is collected");
    assert_eq!(
        nudges,
        [false, false, false, false, true],
        "one nudge, on the fifth run"
    );
}

/// When tokenade's own plumbing reaches `wrap` (a stale shim turned an
/// internal call into a wrapped one), the command runs raw: output untouched,
/// exit code kept.
#[cfg(unix)]
#[test]
fn wrap_runs_an_internal_subprocess_raw_and_keeps_its_exit_code() {
    let h = TempHome::new("wrap-internal-raw");
    let envs = [("TOKENADE_INTERNAL_SUBPROCESS", "1")];
    let (out, err, code) = run_with_env(&["wrap", "echo", "hi", "there"], h.path(), &envs);
    assert_eq!((out.as_str(), code), ("hi there\n", 0), "{err}");
    let (out, err, code) = run_with_env(&["wrap", "sh", "-c", "exit 3"], h.path(), &envs);
    assert_eq!(code, 3, "{out}\n{err}");
}
