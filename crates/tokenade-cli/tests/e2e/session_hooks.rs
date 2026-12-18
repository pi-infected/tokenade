//! Session-scoped hook behaviour: the transcript pruned before a compaction,
//! the head slice a repeat Read is shrunk to, and the argv a Bash hook stages
//! for `filter --staged`.
use super::*;

fn assistant_tool_use(id: &str, name: &str, path: &str) -> String {
    serde_json::json!({"type": "assistant", "message": {"content": [
        {"type": "tool_use", "id": id, "name": name, "input": {"file_path": path}}
    ]}})
    .to_string()
}

fn tool_result(id: &str, text: &str) -> String {
    serde_json::json!({"type": "user", "message": {"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": id, "content": text}
    ]}})
    .to_string()
}

/// A read superseded by an edit of the same file, then a live read.
fn transcript_with_a_superseded_read(stale_body: &str, live_body: &str) -> String {
    [
        assistant_tool_use("t1", "Read", "/a/stale.rs"),
        tool_result("t1", stale_body),
        assistant_tool_use("t2", "Read", "/a/live.rs"),
        tool_result("t2", live_body),
        assistant_tool_use("e1", "Edit", "/a/stale.rs"),
    ]
    .join("\n")
        + "\n"
}

/// PreCompact prunes what the summariser is about to read: the stale read is
/// masked, the live one is kept whole — unless the mask is switched off.
#[test]
fn precompact_masks_a_superseded_read_in_the_transcript() {
    let stale = "stale ".repeat(700);
    let live = "live ".repeat(700);
    for (mask_off, label) in [(false, "pc-mask"), (true, "pc-mask-off")] {
        let h = TempHome::new(label);
        let t = h.path().join("t.jsonl");
        std::fs::write(&t, transcript_with_a_superseded_read(&stale, &live)).unwrap();
        let payload = serde_json::json!({
            "session_id": format!("sess-{label}"),
            "hook_event_name": "PreCompact",
            "transcript_path": t.to_str().unwrap(),
        })
        .to_string();
        let mut c = Command::new(binary());
        c.arg("hookwrap-precompact")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let cmd = e2e_env(&mut c, h.path()).env_remove("TOKENADE_HOOK_DISABLED");
        if mask_off {
            cmd.env("TOKENADE_NO_PRECOMPACT_MASK", "1");
        }
        let mut child = cmd.spawn().unwrap();
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        drop(child.stdin.take());
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{label}: {out:?}");
        let after = std::fs::read_to_string(&t).unwrap();
        assert!(
            after.contains(&live),
            "{label}: the live read is kept whole"
        );
        if mask_off {
            assert!(
                after.contains(&stale),
                "{label}: switched off, nothing is masked"
            );
        } else {
            assert!(
                !after.contains(&stale),
                "{label}: the superseded read is masked"
            );
        }
    }
}

/// After a slice of a file was read, a whole-file Read of it (no `limit`) is
/// shrunk to the 20-line head, its full content staged as context.
#[test]
fn a_whole_file_read_after_a_slice_is_shrunk_to_the_head() {
    let h = TempHome::new("read-whole-after-slice");
    let marker = h.path().join(".tokenade").join("postread-hook-ok");
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    std::fs::write(&marker, "").unwrap();
    let f = h.path().join("big.log");
    let body: String = (0..4_000)
        .map(|i| {
            format!(
                "2024-01-01T00:00:{:02}Z INFO worker {i} processed batch {i}\n",
                i % 60
            )
        })
        .collect();
    std::fs::write(&f, &body).unwrap();
    let read = |input: serde_json::Value| {
        let pre = serde_json::json!({
            "hook_event_name": "PreToolUse", "session_id": "whole-after-slice",
            "transcript_path": "/t", "tool_name": "Read", "tool_input": input,
        });
        run_hook(&["hookwrap-pretool"], h.path(), &pre.to_string())
    };
    let _ = read(serde_json::json!({"file_path": f.to_str().unwrap(), "offset": 1, "limit": 60}));
    let (out, err, _) = read(serde_json::json!({"file_path": f.to_str().unwrap(), "offset": 0}));
    let v: serde_json::Value = serde_json::from_str(out.trim())
        .unwrap_or_else(|_| panic!("whole read not shrunk:\n{out}\n{err}"));
    let updated = &v["hookSpecificOutput"]["updatedInput"];
    assert_eq!(updated["limit"], 20, "{out}");
}

/// `filter --staged <key>` consumes the argv staged under a hex key, and
/// refuses any other key without touching the staging directory.
#[test]
fn filter_staged_consumes_a_hex_key_and_refuses_any_other() {
    let h = TempHome::new("filter-staged");
    let pending = h.path().join("pending");
    std::fs::create_dir_all(&pending).unwrap();
    let good = pending.join("filterargv-ab12");
    let bad = pending.join("filterargv-zz");
    std::fs::write(&good, "git status").unwrap();
    std::fs::write(&bad, "git status").unwrap();
    let envs = [("TOKENADE_READ_PENDING_DIR", pending.to_str().unwrap())];
    let filter = |key: &str| {
        let mut c = Command::new(binary());
        c.args(["filter", "--deliver", "--staged", key])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let cmd = e2e_env(&mut c, h.path());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().unwrap();
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"some plain output\n")
            .unwrap();
        drop(child.stdin.take());
        child.wait_with_output().unwrap()
    };
    let out = filter("zz");
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("some plain output"));
    assert!(bad.exists(), "a non-hex key reads and removes nothing");

    let out = filter("ab12");
    assert!(out.status.success());
    assert!(!good.exists(), "a staged argv is consumed once");
}
