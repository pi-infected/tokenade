//! What `tokenade install`, `ensure-hooks` and `healthcheck` do with a
//! configuration that drifted: a stale binary path, an unparsable file, a host
//! that lost a capability, a hook command that is not ours in shape.
use super::*;

/// Point every hook of `file` at a binary that no longer exists: the state an
/// upgrade or a move leaves behind. The binary a hook names is the STABLE one
/// (an installed `tokenade` on PATH wins over the test build), so it is found
/// in the file rather than assumed.
fn make_stale(file: &Path) {
    let text = std::fs::read_to_string(file).unwrap();
    let mut named: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '\\'))
        .filter(|t| t.starts_with('/') && t.ends_with("/tokenade"))
        .collect();
    named.sort_unstable();
    named.dedup();
    assert!(
        !named.is_empty(),
        "{} names no binary:\n{text}",
        file.display()
    );
    let mut stale = text.clone();
    for exe in named {
        stale = stale.replace(exe, "/old/place/tokenade");
    }
    std::fs::write(file, stale).unwrap();
}

#[test]
fn install_reports_codex_hooks_present_refreshed_and_unparsable() {
    let h = TempHome::new("codex-outcomes");
    std::fs::create_dir_all(h.path().join(".codex")).unwrap();
    let hooks = h.path().join(".codex").join("hooks.json");
    let (out, err, code) = run(&["install"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(hooks.is_file(), "first install writes the Codex hooks");

    let (out, _, _) = run(&["install"], h.path());
    assert!(
        out.contains("✓ Codex passive hooks already present"),
        "{out}"
    );

    make_stale(&hooks);
    let (out, _, _) = run(&["install"], h.path());
    assert!(out.contains("✓ refreshed Codex passive hooks"), "{out}");
    assert!(!std::fs::read_to_string(&hooks)
        .unwrap()
        .contains("/old/place/"));

    std::fs::write(&hooks, "{not json").unwrap();
    let (out, err, _) = run(&["install"], h.path());
    assert!(
        err.contains("✗ Codex passive hooks install"),
        "{out}\n{err}"
    );
    assert_eq!(
        std::fs::read_to_string(&hooks).unwrap(),
        "{not json",
        "an unparsable file is left untouched"
    );
}

#[test]
fn install_warns_when_codex_hooks_cannot_be_trusted() {
    let h = TempHome::new("codex-trust-fail");
    std::fs::create_dir_all(h.path().join(".codex")).unwrap();
    std::fs::write(h.path().join(".codex").join("config.toml"), "x = [").unwrap();
    let (out, err, code) = run(&["install"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        err.contains("⚠ could not auto-trust Codex hooks"),
        "{out}\n{err}"
    );
}

#[test]
fn install_dry_run_names_a_stale_bash_rewrite_hook_without_writing() {
    let h = TempHome::new("bash-rewrite-stale");
    std::fs::create_dir_all(h.path().join(".claude")).unwrap();
    let settings = h.path().join(".claude").join("settings.json");
    let (out, err, code) = run(&["install"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    make_stale(&settings);
    let before = std::fs::read_to_string(&settings).unwrap();

    let (out, err, code) = run(&["install", "--dry-run"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        out.contains("◐ would refresh Claude Code PreToolUse Bash-rewrite hook"),
        "{out}"
    );
    assert!(
        !out.contains("✓ refreshed"),
        "a dry run never claims a refresh it did not write:\n{out}"
    );
    assert_eq!(
        std::fs::read_to_string(&settings).unwrap(),
        before,
        "a dry run writes nothing"
    );

    // The real run heals every stale entry, the passive hooks included.
    let (out, _, _) = run(&["install"], h.path());
    assert!(out.contains("refreshed Claude Code passive hooks"), "{out}");
    assert!(!std::fs::read_to_string(&settings)
        .unwrap()
        .contains("/old/place/"));
}

#[test]
fn install_reports_an_unparsable_claude_settings_file_for_the_bash_hook() {
    let h = TempHome::new("bash-rewrite-unparsable");
    std::fs::create_dir_all(h.path().join(".claude")).unwrap();
    let settings = h.path().join(".claude").join("settings.json");
    std::fs::write(&settings, "{oops").unwrap();
    let (out, err, _) = run(&["install"], h.path());
    assert!(
        err.contains("✗ Claude Code Bash-rewrite hook:"),
        "{out}\n{err}"
    );
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{oops");
}

/// The MCP folding hook follows the host: installed where Claude Code can
/// replace a tool's output, removed again where it cannot.
#[test]
fn install_removes_the_mcp_folding_hook_from_a_claude_without_updated_tool_output() {
    let h = TempHome::new("mcp-post-capability");
    std::fs::create_dir_all(h.path().join(".claude")).unwrap();
    let settings = h.path().join(".claude").join("settings.json");
    let cap = |v: &str| {
        run_with_env(
            &["install"],
            h.path(),
            &[("TOKENADE_CAP_UPDATED_TOOL_OUTPUT", v)],
        )
    };
    let (out, err, code) = cap("1");
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(std::fs::read_to_string(&settings)
        .unwrap()
        .contains("hookwrap-mcp-post"));
    let (out, err, code) = cap("0");
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        out.contains("removed Claude Code MCP folding hook"),
        "{out}"
    );
    assert!(!std::fs::read_to_string(&settings)
        .unwrap()
        .contains("hookwrap-mcp-post"));
}

#[test]
fn install_rejects_a_typoed_profile_with_a_suggestion() {
    let h = TempHome::new("profile-typo");
    std::fs::create_dir_all(h.path().join(".claude")).unwrap();
    let (out, err, code) = run(&["install", "--profile", "codeing"], h.path());
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(
        err.contains("unknown profile — did you mean `coding`?"),
        "{err}"
    );
    assert!(!h.path().join(".claude").join("settings.json").exists());
}

/// `ensure-hooks` re-points the Cursor CLI status line at the installed
/// binary. Run from a copy outside `target/`: a build-dir binary never touches
/// the user's configuration.
#[test]
fn ensure_hooks_heals_a_stale_statusline_in_the_cursor_cli_config() {
    let h = TempHome::new("ensure-hooks-statusline");
    std::fs::create_dir_all(h.path().join(".cursor")).unwrap();
    let cfg = h.path().join(".cursor").join("cli-config.json");
    std::fs::write(&cfg, "{}").unwrap();
    let (out, err, code) = run_copied(&["install"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    let wired = std::fs::read_to_string(&cfg).unwrap();
    assert!(
        wired.contains("statusline"),
        "install wires the ticker:\n{wired}"
    );

    std::fs::write(
        &cfg,
        r#"{"statusLine":{"command":"/old/place/tokenade statusline","type":"command"}}"#,
    )
    .unwrap();
    let (out, err, code) = run_copied(&["ensure-hooks", "--force"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    let healed = std::fs::read_to_string(&cfg).unwrap();
    assert!(
        !healed.contains("/old/place/") && healed.contains("tokenade statusline"),
        "the status line names an existing binary again:\n{healed}"
    );
    assert!(
        !out.contains("nothing to repair") && out.contains("re-asserted"),
        "the rewrite is reported as a repair:\n{out}"
    );
}

/// A drifted hook command is reported, cut to 120 characters — on a character
/// boundary: the cut used to slice bytes and panicked inside a multi-byte one.
#[test]
fn healthcheck_reports_a_suspicious_hook_command_with_multibyte_text() {
    let h = TempHome::new("healthcheck-multibyte");
    std::fs::create_dir_all(h.path().join(".claude")).unwrap();
    // 27 ASCII bytes, then 2-byte characters: byte 120 falls inside one.
    let cmd = format!("tokenade hookwrap && echo x{}", "é".repeat(80));
    assert!(!cmd.is_char_boundary(120));
    let settings = serde_json::json!({"hooks": {"PostToolUse": [
        {"matcher": "Bash", "hooks": [{"type": "command", "command": cmd}]}
    ]}});
    std::fs::write(
        h.path().join(".claude").join("settings.json"),
        settings.to_string(),
    )
    .unwrap();
    let (out, err, _) = run(&["healthcheck"], h.path());
    assert!(!err.contains("panicked"), "healthcheck panicked:\n{err}");
    assert!(
        out.contains("suspicious hook command: tokenade hookwrap && echo x"),
        "{out}"
    );
}

/// `TOKENADE_NO_HOOK=1` opts out of the Codex hooks silently: no hooks file,
/// and no line claiming one.
#[test]
fn install_writes_no_codex_hooks_when_hooks_are_opted_out() {
    let h = TempHome::new("codex-opted-out");
    std::fs::create_dir_all(h.path().join(".codex")).unwrap();
    let (out, err, code) = run_with_env(&["install"], h.path(), &[("TOKENADE_NO_HOOK", "1")]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        !format!("{out}{err}").contains("Codex passive hooks"),
        "{out}\n{err}"
    );
    assert!(!h.path().join(".codex").join("hooks.json").exists());
}

/// The table-driven hosts (Droid: [`HOOK_INSTALLS`]; Qwen Code:
/// `BEFORE_TOOL_INSTALLS`) also name a stale hook as « would refresh » in a
/// dry run, and write nothing.
#[test]
fn install_dry_run_names_stale_droid_and_qwen_hooks_without_writing() {
    let h = TempHome::new("dry-run-table-hosts");
    for dir in [".factory", ".qwen"] {
        std::fs::create_dir_all(h.path().join(dir)).unwrap();
    }
    let (out, err, code) = run(&["install"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    let settings = [
        h.path().join(".factory").join("hooks.json"),
        h.path().join(".qwen").join("settings.json"),
    ];
    for f in &settings {
        make_stale(f);
    }
    let before: Vec<String> = settings
        .iter()
        .map(|f| std::fs::read_to_string(f).unwrap())
        .collect();

    let (out, err, code) = run(&["install", "--dry-run"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("◐ would refresh Droid hooks"), "{out}");
    assert!(
        out.contains("◐ would refresh Qwen Code PreToolUse hook"),
        "{out}"
    );
    assert!(!out.contains("✓ refreshed"), "{out}");
    for (f, b) in settings.iter().zip(&before) {
        assert_eq!(&std::fs::read_to_string(f).unwrap(), b, "{}", f.display());
    }
    let (out, err, code) = run(&["install"], h.path());
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("✓ refreshed Droid hooks"), "{out}");
    assert!(
        out.contains("✓ refreshed Qwen Code PreToolUse hook"),
        "{out}"
    );
}

/// The rules files of the two agents present on these tests' machine.
fn lessons(h: &TempHome) -> Vec<bool> {
    [".claude/CLAUDE.md", ".codex/AGENTS.md"]
        .iter()
        .map(|f| {
            std::fs::read_to_string(h.path().join(f)).is_ok_and(|s| s.contains("tokenade map"))
        })
        .collect()
}

fn home_with_two_agents(name: &str) -> TempHome {
    let h = TempHome::new(name);
    for d in [".claude", ".codex", "work", ".tokenade"] {
        std::fs::create_dir_all(h.path().join(d)).unwrap();
    }
    // The daily disk GC already ran, as in the spec's own workdir
    // (project_scaffold/mbt.json). On a fresh home the first command starts it
    // as a detached `tokenade evict-stale`, which repairs the rules files when
    // it starts, like every command, with the scope saved at that moment. On
    // a loaded CI runner it started after the test had removed the Codex file
    // and put it back (CI 2026-12-21): right for the product, a race here.
    std::fs::write(h.path().join(".tokenade/.last_disk_gc"), "1").unwrap();
    h
}

fn session_start(h: &TempHome) {
    let work = h.path().join("work");
    let event = serde_json::json!({
        "session_id": "s1", "source": "startup", "hook_event_name": "SessionStart",
        "cwd": work.display().to_string(),
    });
    run_hook(&["hookwrap-sessionstart"], h.path(), &event.to_string());
}

/// Decision of 2026-12-18 (project_scaffold/CDC.md rule 5): the lesson reaches
/// an agent's rules file through `tokenade install` and nothing else. The npm
/// postinstall runs `--version`, which used to write it for every agent.
// qcheck-test: family=behavioral item=510 covers=project_scaffold/5
#[test]
fn nothing_is_written_to_the_rules_files_before_the_install_nor_after_the_uninstall() {
    let h = home_with_two_agents("rules-need-install");
    run_copied(&["--version"], h.path());
    session_start(&h);
    assert_eq!(lessons(&h), [false, false], "written without an install");
    assert!(!h.path().join("work/AGENTS.md").exists());

    // The same copy installs and repairs: a binary other than the one the
    // hooks name is a visitor and repairs nothing.
    let (out, err, code) = run_copied(&["install", "--yes"], h.path());
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(lessons(&h), [true, true], "the install writes them");

    // Installed, a lost lesson comes back on its own, by either path.
    std::fs::remove_file(h.path().join(".codex/AGENTS.md")).unwrap();
    run_copied(&["--version"], h.path());
    assert_eq!(lessons(&h), [true, true], "repaired by a plain run");
    std::fs::remove_file(h.path().join(".codex/AGENTS.md")).unwrap();
    session_start(&h);
    assert_eq!(lessons(&h), [true, true], "repaired at session start");

    let (out, err, code) = run_copied(&["uninstall", "--headless", "--keep-data"], h.path());
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(lessons(&h), [false, false], "the uninstall removes them");
    run_copied(&["--version"], h.path());
    session_start(&h);
    assert_eq!(lessons(&h), [false, false], "back after an uninstall");
}

/// Every command repairs the rules files first, except `install`: it writes
/// them itself, for the scope it was just given, and leaves the rest alone.
// qcheck-test: family=behavioral covers=project_scaffold/2
#[test]
fn an_only_install_does_not_first_repair_the_agents_it_leaves_out() {
    let h = home_with_two_agents("only-no-heal-first");
    run_copied(&["install", "--yes"], h.path());
    assert_eq!(lessons(&h), [true, true]);
    std::fs::remove_file(h.path().join(".codex/AGENTS.md")).unwrap();
    let (out, err, code) = run_copied(&["install", "--yes", "--only", "claude-code"], h.path());
    assert_eq!(code, 0, "{out}{err}");
    // Failed once on CI (2026-12-21, [true, true]) and never in hundreds of
    // local runs: keep what the install said, so the next failure names who
    // wrote the Codex file.
    let codex = std::fs::read_to_string(h.path().join(".codex/AGENTS.md")).unwrap_or_default();
    assert_eq!(
        lessons(&h),
        [true, false],
        "install said:\n{out}{err}\n.codex/AGENTS.md:\n{codex}"
    );
}

/// A refused `--only` installs nothing, so nothing may be repaired after it.
// qcheck-test: family=adversarial item=510 covers=project_scaffold/2
#[test]
fn a_refused_install_does_not_count_as_an_install() {
    let h = home_with_two_agents("refused-install");
    let (_o, err, code) = run_in(
        &["install", "--yes", "--only", "codx"],
        h.path(),
        &h.path().join("work"),
    );
    assert_ne!(code, 0, "{err}");
    assert!(!h.path().join(".tokenade/installed-at").exists());
    run_copied(&["--version"], h.path());
    session_start(&h);
    assert_eq!(lessons(&h), [false, false]);
}

/// Issue #22: with `CLAUDE_CONFIG_DIR` set, Claude Code keeps folder trust in
/// `$CLAUDE_CONFIG_DIR/.claude.json`, and `~/.claude.json` is not read at all.
/// The check read the home file, so it warned about a trusted folder and kept
/// quiet about one only the inactive file trusted.
// qcheck-test: family=functional item=22 covers=healthcheck/workspace_trust
#[test]
fn healthcheck_reads_folder_trust_from_the_active_claude_config() {
    let h = TempHome::new("hc-trust-config-dir");
    let work = h.path().join("work");
    let alt = h.path().join("alt-claude");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&alt).unwrap();
    let trusted = |dir: &Path| {
        serde_json::json!({"projects": {dir.display().to_string(): {"hasTrustDialogAccepted": true}}})
            .to_string()
    };
    let health = || {
        let mut c = Command::new(binary());
        c.arg("healthcheck");
        let out = e2e_env(&mut c, h.path())
            .env("CLAUDE_CONFIG_DIR", &alt)
            .current_dir(&work)
            .output()
            .expect("run healthcheck");
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
    };
    // Trusted only in the file Claude Code does not read: warned.
    std::fs::write(h.path().join(".claude.json"), trusted(&work)).unwrap();
    std::fs::write(alt.join(".claude.json"), r#"{"projects":{}}"#).unwrap();
    let out = health();
    assert!(out.contains("has not trusted"), "{out:.1500}");
    // Trusted in the active file: quiet.
    std::fs::write(alt.join(".claude.json"), trusted(&work)).unwrap();
    let out = health();
    assert!(!out.contains("has not trusted"), "{out:.1500}");
}
