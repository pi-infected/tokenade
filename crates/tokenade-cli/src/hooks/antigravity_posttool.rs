//! PostToolUse handler for Antigravity CLI (`agy`)
//! (`tokenade hookwrap-antigravity-post`).
//!
//! **What changed on the host.** The first integration (2026-08-25 probe)
//! wrote only `PreToolUse`, because `PostToolUse` then carried no tool output
//! and could only answer `{}`. Antigravity CLI 1.5.22+ passes the output as a
//! `result` string and accepts `{"overwriteResult": "<text>"}` to replace what
//! the model sees (#25). Measured on `agy 1.6.6` (2026-12-31, a probe bundle
//! that logged every payload and replaced one): the replacement reached the
//! model verbatim, for `read_file` and `run_command` alike.
//!
//! **Which tools, and why each one.**
//! * `read_file` — the result is `Showing lines A-B of N` followed by the raw
//!   slice (≤ 800 lines / 45 KiB a page). The slice is compacted with the
//!   path as hint, bounded, and folded to a §ref when the session already
//!   holds the identical page. The header line is kept: it is how the agent
//!   pages through the file.
//! * `search_web` — the shared web compactor (`compact_web_result`), the
//!   question as intent. agy already returns a summary, so the net-savings
//!   gate declines most of these; the channel is wired so a long result is
//!   not the one that slips through.
//! * `call_mcp_tool` / `mcp_<server>_<tool>` — the MCP folder of the proxy and
//!   of the other agents' hooks, fed the same `content` envelope. A result agy
//!   already spilled to a file (`The output was large and was saved to: …`) is
//!   left alone: the agent reads that file through `read_file`, which is
//!   compacted above.
//! * `write_file` / `edit_file` — never replaced; they move the write
//!   generation so replay and the loop guard stop trusting older output.
//!
//! `run_command` is NOT here: its output is already compacted by the
//! `PreToolUse` rewrite to `tokenade wrap`, and a second pass would fold a
//! fold.
//!
//! Every path is FAIL-OPEN: a guard, parse or shape problem prints nothing
//! and exits 0, and agy keeps the native result. An error result is never
//! compacted, only scrubbed of secrets. Bypass: `TOKENADE_HOOK_DISABLED=1`;
//! `TOKENADE_NO_MCP_HOOK=1` for the MCP channel alone.
use super::*;

/// Below this, a `read_file` page is served as is — the same floor as the
/// Gemini and Cursor read redirects (`compact_read_to_temp`).
const READ_MIN_BYTES: usize = 4096;

/// What agy answers in place of a large MCP result: the output went to a file
/// and the agent is told where.
const SPILLED_TO_FILE: &str = "The output was large and was saved to:";

/// A replacement to hand back, with what the caller books for it.
#[derive(Debug)]
pub(crate) struct AgyReplacement {
    pub(crate) text: String,
    /// The gain row this replacement books, when the channel does not book
    /// its own (`None`: already booked inside the folder, or redact-only).
    pub(crate) book: Option<(&'static str, String, usize, usize)>,
    /// Which channel produced it, for the debug log.
    pub(crate) channel: &'static str,
}

/// Entry point of `tokenade hookwrap-antigravity-post`.
pub(crate) fn cmd_hookwrap_antigravity_post() -> i32 {
    let started = std::time::Instant::now();
    if hook_disabled_by_env() {
        return 0;
    }
    let Some(input) = crate::hooks::stdin::read_capped(
        "hookwrap-antigravity-post",
        crate::hooks::stdin::MAX_OUTPUT_STDIN_BYTES,
        started,
    ) else {
        return 0;
    };
    let Some(parsed) = crate::hooks::stdin::parse_event(&input) else {
        return 0;
    };
    // This process IS the Antigravity hook: book its rows to that agent,
    // whatever the parent process tree says.
    std::env::set_var("TOKENADE_AGENT", "antigravity");
    crate::hooks::tag_session_from_event(&parsed);
    let Some(out) = antigravity_post_decision(&parsed, &input) else {
        tokenade_core::debug_log::log(
            "hookwrap-antigravity-post",
            "no_change",
            serde_json::json!({"elapsed_ms": started.elapsed().as_millis() as u64}),
        );
        return 0;
    };
    println!("{}", serde_json::json!({ "overwriteResult": out.text }));
    if let Some((op, label, before, after)) = &out.book {
        if after < before {
            gain_log::record(
                "hook",
                op,
                label,
                tokenade_core::Savings::new(*before, *after),
            );
        }
    }
    tokenade_core::debug_log::log(
        "hookwrap-antigravity-post",
        "replaced",
        serde_json::json!({
            "channel": out.channel,
            "after_bytes": out.text.len(),
            "elapsed_ms": started.elapsed().as_millis() as u64,
        }),
    );
    0
}

/// The decision, apart from stdin and the gain ledger. `raw_input` is the
/// event as received — the write generation keys its session off it.
pub(crate) fn antigravity_post_decision(
    parsed: &serde_json::Value,
    raw_input: &str,
) -> Option<AgyReplacement> {
    if parsed.get("hookEventName").and_then(|v| v.as_str()) != Some("PostToolUse") {
        return None;
    }
    let tool = parsed.pointer("/toolCall/name").and_then(|v| v.as_str())?;
    let args = parsed.pointer("/toolCall/args");
    if tool_is(tool, "write_file") || tool_is(tool, "edit_file") {
        crate::hooks::session_lifecycle::bump_write_generation(Some(raw_input));
        return None;
    }
    let result = parsed.get("result").and_then(|v| v.as_str()).unwrap_or("");
    if result.is_empty() {
        // agy < 1.5.22 sends no `result`: nothing to replace.
        return None;
    }
    let errored = parsed
        .get("error")
        .and_then(|v| v.as_str())
        .is_some_and(|e| !e.is_empty());
    let folded = if errored || tokenade_core::fold_marker::already_folded(result) {
        None
    } else if tool_is(tool, "read_file") {
        read_replacement(parsed, result, args)
    } else if tool_is(tool, "search_web") {
        web_replacement(tool, result, args)
    } else if is_mcp_tool(tool) {
        mcp_replacement(tool, result, args)
    } else {
        None
    };
    match folded {
        // The folders do not all scrub; the print site does, once.
        Some(mut r) => {
            r.text = tokenade_core::redact::redact_for_model(&r.text);
            Some(r)
        }
        // No fold, but secrets must still not reach the model — error results
        // included: a failed call echoing a token is exactly that leak.
        None => {
            let safe = tokenade_core::redact::redact_for_model(result);
            (safe != result).then_some(AgyReplacement {
                text: safe,
                book: None,
                channel: "redact",
            })
        }
    }
}

/// `call_mcp_tool` (lazy MCP) or an eager `mcp_<server>_<tool>`.
pub(crate) fn is_mcp_tool(tool: &str) -> bool {
    tool_is(tool, "call_mcp_tool") || tool.to_ascii_lowercase().starts_with("mcp_")
}

/// `Showing lines A-B of N` + the slice → `(header, slice)`. A result without
/// that header is all slice.
pub(crate) fn split_read_header(result: &str) -> (Option<&str>, &str) {
    match result.split_once('\n') {
        Some((first, rest)) if first.starts_with("Showing lines ") => (Some(first), rest),
        _ => (None, result),
    }
}

fn read_replacement(
    parsed: &serde_json::Value,
    result: &str,
    args: Option<&serde_json::Value>,
) -> Option<AgyReplacement> {
    let args = args?;
    let path = args.get("Path").and_then(|v| v.as_str())?;
    if crate::hooks::read_staging::is_a_stashed_copy(path) {
        return None;
    }
    let (header, body) = split_read_header(result);
    if body.len() < READ_MIN_BYTES {
        return None;
    }
    let before = tokenade_core::tokenizer::estimate(body);
    let (_kind, compacted, _sav) = tokenade_core::auto::compact_with_path_hint(body, path);
    let compacted_tokens = tokenade_core::tokenizer::estimate(&compacted);
    let hint = tokenade_core::disclose::SourceHint::File(std::path::PathBuf::from(path));
    let bounded =
        crate::compactors::bound_delivery(compacted, hint.clone(), "antigravity-read-compact");
    let cwd = event_cwd(parsed);
    // The page, not the file: two pages of one file are two reads.
    let range = ["StartLine", "EndLine", "ByteOffset"]
        .map(|k| args.get(k).map(|v| v.to_string()).unwrap_or_default())
        .join(":");
    let key = format!("antigravity-read:{path}:{range}");
    let raw_fp = tokenade_core::dedup_ref::hash_content(body.as_bytes());
    let safe_label = tokenade_core::redact::redact(path);
    let served = crate::wrap::fold_or_register_dedup(
        bounded,
        crate::wrap::DedupSite {
            channel: "read",
            op: "read_dedup",
            cwd: &cwd,
            key: &key,
            shell_cmd: "",
            safe_label: &safe_label,
            filter_label: "antigravity-read-compact",
            session: crate::hooks::session_id_of(parsed),
            raw_fingerprint: &raw_fp,
        },
    );
    if served == body {
        return None;
    }
    let dropped = before.saturating_sub(tokenade_core::tokenizer::estimate(&served));
    let served =
        crate::wrap::attach_drop_recovery(served, body, dropped, before, &hint, "antigravity-read");
    let text = match header {
        Some(h) => format!("{h}\n{served}"),
        None => served,
    };
    if text.len() >= result.len() {
        return None;
    }
    Some(AgyReplacement {
        text,
        // The compactor's own row, raw → compacted. The bounding and the
        // dedup fold book theirs (compacted → delivered) and the rows tile.
        book: Some((
            "antigravity_read_compact",
            safe_label,
            before,
            compacted_tokens,
        )),
        channel: "read",
    })
}

fn web_replacement(
    tool: &str,
    result: &str,
    args: Option<&serde_json::Value>,
) -> Option<AgyReplacement> {
    let intent = args
        .and_then(|a| a.get("query"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let web = compact_web_result(
        result,
        intent,
        "antigravity-web",
        "hookwrap-antigravity-post",
        tool,
    )?;
    let label: String = format!("{tool} {intent}")
        .trim()
        .chars()
        .take(120)
        .collect();
    Some(AgyReplacement {
        text: web.replacement,
        book: Some((
            "antigravity_web_compact",
            label,
            web.before_tokens,
            web.after_tokens,
        )),
        channel: "web",
    })
}

fn mcp_replacement(
    tool: &str,
    result: &str,
    args: Option<&serde_json::Value>,
) -> Option<AgyReplacement> {
    if std::env::var_os("TOKENADE_NO_MCP_HOOK").is_some() || result.starts_with(SPILLED_TO_FILE) {
        return None;
    }
    let (server, bare, tool_args) = if tool_is(tool, "call_mcp_tool") {
        let a = args?;
        (
            a.get("ServerName")?.as_str()?.to_string(),
            a.get("ToolName")?.as_str()?.to_string(),
            a.get("Arguments"),
        )
    } else {
        let (s, t) = split_eager_mcp_name(tool, &configured_mcp_servers())?;
        (s, t, args)
    };
    // agy hands over the tool's text. When that text is itself an MCP result
    // object, fold it as one; otherwise rebuild the envelope the folder reads.
    let as_object = serde_json::from_str::<serde_json::Value>(result)
        .ok()
        .filter(|v| v.get("content").is_some_and(|c| c.is_array()));
    let response = as_object
        .clone()
        .unwrap_or_else(|| serde_json::json!({"content": [{"type": "text", "text": result}]}));
    let folded = crate::hooks::mcp_posttool::fold_mcp_result(
        &format!("mcp__{server}__{bare}"),
        tool_args,
        &response,
    )?;
    let text = if as_object.is_some() {
        serde_json::to_string(&folded).ok()?
    } else {
        folded
            .get("content")?
            .as_array()?
            .iter()
            .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    if text.is_empty() || text.len() >= result.len() {
        return None;
    }
    // The MCP folder books its own row, as it does for the proxy.
    Some(AgyReplacement {
        text,
        book: None,
        channel: "mcp",
    })
}

/// `mcp_<server>_<tool>` → `(server, tool)`. A server name may itself hold
/// underscores, so the longest configured server that prefixes the name
/// wins; with none configured, the first underscore splits.
pub(crate) fn split_eager_mcp_name(name: &str, servers: &[String]) -> Option<(String, String)> {
    let rest = name
        .get(4..)
        .filter(|_| name[..4].eq_ignore_ascii_case("mcp_"))?;
    let known = servers
        .iter()
        .filter(|s| {
            rest.len() > s.len() + 1
                && rest.starts_with(s.as_str())
                && rest.as_bytes()[s.len()] == b'_'
        })
        .max_by_key(|s| s.len());
    match known {
        Some(s) => Some((s.clone(), rest[s.len() + 1..].to_string())),
        None => rest
            .split_once('_')
            .filter(|(s, t)| !s.is_empty() && !t.is_empty())
            .map(|(s, t)| (s.to_string(), t.to_string())),
    }
}

/// The MCP servers agy knows, from its own `mcp_config.json`. Empty on any
/// read or parse problem — the split then falls back to the first underscore.
fn configured_mcp_servers() -> Vec<String> {
    let Some(home) = tokenade_core::platform::home_dir() else {
        return Vec::new();
    };
    std::fs::read_to_string(home.join(".gemini").join("config").join("mcp_config.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| {
            v.get("mcpServers")
                .and_then(|m| m.as_object())
                .map(|m| m.keys().cloned().collect())
        })
        .unwrap_or_default()
}

/// The workspace this event runs in: `cwd`, else the first workspace path,
/// else the hook's own directory.
fn event_cwd(parsed: &serde_json::Value) -> std::path::PathBuf {
    parsed
        .get("cwd")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| parsed.pointer("/workspacePaths/0").and_then(|v| v.as_str()))
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The payload agy 1.6.6 sends, field for field (2026-12-31 probe).
    pub(super) fn event(tool: &str, args: serde_json::Value, result: &str) -> serde_json::Value {
        serde_json::json!({
            "artifactDirectoryPath": "/tmp/agy/brain/c0ffee",
            "conversationId": "5a0bf50b-a2f5-463d-be26-264201ba1753",
            "cwd": "/tmp",
            "error": "",
            "hookEventName": "PostToolUse",
            "lastUserInput": "read it",
            "modelName": "gemini-helium-high",
            "result": result,
            "rootConversationId": "5a0bf50b-a2f5-463d-be26-264201ba1753",
            "stepIdx": 3,
            "toolCall": {"args": args, "id": "1", "name": tool},
        })
    }

    fn decide(v: &serde_json::Value) -> Option<AgyReplacement> {
        antigravity_post_decision(v, &v.to_string())
    }

    fn noisy_log(lines: usize) -> String {
        (0..lines)
            .map(|i| {
                format!(
                    "2026-12-31T10:00:{:02}Z INFO worker={} cache hit key=item-{i}",
                    i % 60,
                    i % 4
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_read_header
    #[test]
    fn the_read_header_is_split_from_the_slice_and_kept_apart() {
        assert_eq!(
            split_read_header("Showing lines 1-800 of 2000\nline 1\nline 2"),
            (Some("Showing lines 1-800 of 2000"), "line 1\nline 2")
        );
        assert_eq!(
            split_read_header("no header\nhere"),
            (None, "no header\nhere")
        );
        assert_eq!(split_read_header("one line"), (None, "one line"));
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_read_compact
    #[test]
    fn a_large_read_is_compacted_under_its_paging_header() {
        let _g = tokenade_core::platform::ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _rw = crate::tests::env_guard();
        let body = noisy_log(600);
        let result = format!("Showing lines 1-600 of 600\n{body}");
        let v = event(
            "read_file",
            serde_json::json!({"Path": "/var/log/app.log"}),
            &result,
        );
        let out = decide(&v).expect("a 600-line log page folds");
        assert_eq!(out.channel, "read");
        assert!(
            out.text.starts_with("Showing lines 1-600 of 600\n"),
            "the paging header is how the agent pages on: {}",
            &out.text[..80.min(out.text.len())]
        );
        assert!(out.text.len() < result.len());
        let (op, _, before, after) = out.book.expect("the compactor row");
        assert_eq!(op, "antigravity_read_compact");
        assert!(after < before);
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_read_compact
    #[test]
    fn a_small_read_is_served_as_is() {
        let v = event(
            "read_file",
            serde_json::json!({"Path": "/tmp/small.txt"}),
            "Showing lines 1-1 of 1\nhello world",
        );
        assert!(decide(&v).is_none());
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_post_guards
    #[test]
    fn an_error_result_is_never_compacted() {
        let mut v = event(
            "read_file",
            serde_json::json!({"Path": "/var/log/app.log"}),
            &format!("Showing lines 1-600 of 600\n{}", noisy_log(600)),
        );
        v["error"] = serde_json::json!("permission denied");
        assert!(decide(&v).is_none());
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_post_guards
    #[test]
    fn only_a_post_tool_event_is_answered() {
        let mut v = event(
            "read_file",
            serde_json::json!({"Path": "/var/log/app.log"}),
            &format!("Showing lines 1-600 of 600\n{}", noisy_log(600)),
        );
        v["hookEventName"] = serde_json::json!("PreToolUse");
        assert!(decide(&v).is_none());
        let mut v = event("read_file", serde_json::json!({"Path": "/x"}), "");
        v.as_object_mut().unwrap().remove("result");
        assert!(decide(&v).is_none(), "agy < 1.5.22 sends no result");
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_post_guards
    #[test]
    fn a_tool_outside_the_channels_is_left_alone() {
        let v = event("browser_get_dom", serde_json::json!({}), &noisy_log(600));
        assert!(decide(&v).is_none());
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_redact
    #[test]
    fn a_secret_is_scrubbed_even_when_nothing_folds() {
        let secret = format!("ghp_{}", "a1B2c3D4e5F6g7H8i9J0".repeat(2));
        let mut v = event(
            "read_file",
            serde_json::json!({"Path": "/tmp/.env"}),
            &format!("Showing lines 1-1 of 1\nGITHUB_TOKEN={secret}"),
        );
        let out = decide(&v).expect("the token must not reach the model");
        assert_eq!(out.channel, "redact");
        assert!(!out.text.contains(&secret), "{}", out.text);
        assert!(out.book.is_none(), "a scrub is not a saving");
        // An error result is scrubbed too.
        v["error"] = serde_json::json!("failed");
        assert!(!decide(&v).expect("scrubbed").text.contains(&secret));
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_write_tracking
    #[test]
    fn a_write_is_never_replaced() {
        for tool in ["write_file", "edit_file"] {
            let v = event(
                tool,
                serde_json::json!({"Path": "/tmp/a.txt", "Target": "a", "Replacement": "b"}),
                "Made 1 replacement in /tmp/a.txt starting at line 1 (+1/-1 lines).",
            );
            assert!(decide(&v).is_none(), "{tool}");
        }
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_mcp_fold
    #[test]
    fn a_lazy_mcp_result_goes_through_the_mcp_folder() {
        let _g = tokenade_core::platform::ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _rw = crate::tests::env_guard();
        let logs = noisy_log(300);
        let v = event(
            "call_mcp_tool",
            serde_json::json!({"Arguments": {}, "ServerName": "probe", "ToolName": "get_logs"}),
            &logs,
        );
        let out = decide(&v).expect("300 log lines fold");
        assert_eq!(out.channel, "mcp");
        assert!(out.text.len() < logs.len());
        assert!(out.book.is_none(), "the MCP folder books its own row");
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_mcp_fold
    #[test]
    fn a_result_agy_spilled_to_a_file_is_left_to_the_read_channel() {
        let v = event(
            "call_mcp_tool",
            serde_json::json!({"Arguments": {}, "ServerName": "probe", "ToolName": "get_logs"}),
            "The output was large and was saved to: file:///tmp/agy/steps/9/output.txt",
        );
        assert!(decide(&v).is_none());
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_mcp_fold
    #[test]
    fn an_eager_mcp_name_splits_on_the_longest_known_server() {
        let servers = vec!["git".to_string(), "git_hub".to_string()];
        assert_eq!(
            split_eager_mcp_name("mcp_git_hub_list_issues", &servers),
            Some(("git_hub".into(), "list_issues".into()))
        );
        assert_eq!(
            split_eager_mcp_name("mcp_git_log", &servers),
            Some(("git".into(), "log".into()))
        );
        assert_eq!(
            split_eager_mcp_name("mcp_other_tool_x", &[]),
            Some(("other".into(), "tool_x".into()))
        );
        assert_eq!(split_eager_mcp_name("mcp_", &[]), None);
        assert_eq!(split_eager_mcp_name("mcp_nounderscore", &[]), None);
        assert_eq!(split_eager_mcp_name("run_command", &[]), None);
        assert!(
            is_mcp_tool("MCP_x_y") && is_mcp_tool("call_mcp_tool") && !is_mcp_tool("read_file")
        );
    }

    // qcheck-test: family=functional covers=hookwrap/antigravity_web_compact
    #[test]
    fn a_short_web_summary_stays_native() {
        let v = event(
            "search_web",
            serde_json::json!({"query": "tokio worker threads default"}),
            "The search returned the following summary:\nBy default Tokio uses one worker per core.",
        );
        assert!(decide(&v).is_none());
    }
}
