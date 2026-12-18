//! The native web tools' hooks (WebFetch, WebSearch) and the batch nudge they
//! share with `tokenade search`. Hermetic: a page is served by a loopback
//! server reached as an HTTP proxy, and no search engine is ever called
//! (`TOKENADE_ENGINE_BUDGET=0`).
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// A hook run with extra environment (the proxy, the search budget).
fn run_hook_env(
    args: &[&str],
    home: &Path,
    payload: &str,
    envs: &[(&str, &str)],
) -> (String, String, i32) {
    let mut c = Command::new(binary());
    c.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let cmd = e2e_env(&mut c, home).env_remove("TOKENADE_HOOK_DISABLED");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("spawn tokenade");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

/// A loopback server answering every request with `body`, for at most 30 s.
/// Returns its port and the number of requests it has served so far.
fn serve_page(body: String) -> (u16, Arc<AtomicUsize>) {
    use std::io::{BufRead, BufReader};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let served = Arc::new(AtomicUsize::new(0));
    let count = served.clone();
    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while std::time::Instant::now() < deadline {
            let mut sock = match listener.accept() {
                Ok((s, _)) => s,
                Err(_) => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                }
            };
            let _ = sock.set_nonblocking(false);
            let mut reader = BufReader::new(sock.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                line.clear();
            }
            count.fetch_add(1, Ordering::SeqCst);
            let _ = write!(
                sock,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (port, served)
}

fn lion_page() -> String {
    let paras: String = (0..200)
        .map(|i| {
            format!(
                "<p>Paragraph {i}: the lion is a large cat of the genus Panthera native to \
                 Africa and India, with a muscular body and a deep chest.</p>"
            )
        })
        .collect();
    format!("<html><head><title>Lions</title></head><body>{paras}</body></html>")
}

/// The first WebFetch of a URL fetches it; the second, in the same session,
/// is served from the session cache — no second request reaches the server.
#[test]
fn webfetch_hook_serves_a_repeat_fetch_from_the_session_cache() {
    let h = TempHome::new("webfetch-cache");
    let (port, served) = serve_page(lion_page());
    let proxy = format!("http://127.0.0.1:{port}");
    let envs = [
        ("HTTP_PROXY", proxy.as_str()),
        ("http_proxy", proxy.as_str()),
        ("NO_PROXY", ""),
        ("no_proxy", ""),
    ];
    // A public-looking host: the SSRF guard leaves loopback URLs to native.
    let payload = serde_json::json!({
        "session_id": "sess-webfetch-cache",
        "hook_event_name": "PreToolUse",
        "tool_name": "WebFetch",
        "tool_input": {"url": "http://lions.example/page.html", "prompt": "what genus is the lion"},
    })
    .to_string();
    let reason = || {
        let (out, err, code) = run_hook_env(&["hookwrap-pretool"], h.path(), &payload, &envs);
        assert_eq!(code, 0, "{out}\n{err}");
        let v: serde_json::Value = serde_json::from_str(out.trim())
            .unwrap_or_else(|_| panic!("not a hook decision:\n{out}\n{err}"));
        v["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    let first = reason();
    assert!(first.contains("FETCH OK"), "{first}");
    assert!(first.contains("Panthera"), "the answer is served:\n{first}");
    let second = reason();
    assert!(
        second.contains("was fetched") && second.contains("in this session"),
        "the repeat says the page is already in context:\n{second}"
    );
    assert_eq!(
        served.load(Ordering::SeqCst),
        1,
        "the repeat fetch must come from the session cache"
    );
}

/// The second single WebSearch of a session teaches batching, and the search
/// itself is left to the native tool when no engine is usable.
#[test]
fn websearch_hook_nudges_toward_batching_on_the_second_single_search() {
    let h = TempHome::new("websearch-nudge");
    let state = h.path().join("ws-state");
    let state = state.to_str().unwrap();
    let envs = [
        ("TOKENADE_ENGINE_BUDGET", "0"),
        ("TOKENADE_WEBSEARCH_STATE_DIR", state),
    ];
    let payload = serde_json::json!({
        "session_id": "sess-websearch-nudge",
        "hook_event_name": "PreToolUse",
        "tool_name": "WebSearch",
        "tool_input": {"query": "rust tokio cancellation"},
    })
    .to_string();
    let (out1, err1, _) = run_hook_env(&["hookwrap-pretool"], h.path(), &payload, &envs);
    assert!(
        !err1.contains("single web search"),
        "the first call is legitimate:\n{err1}"
    );
    assert!(out1.trim().is_empty(), "no engine: native runs:\n{out1}");
    let (out2, err2, code) = run_hook_env(&["hookwrap-pretool"], h.path(), &payload, &envs);
    assert_eq!(code, 0, "{out2}\n{err2}");
    assert!(err2.contains("2nd single web search"), "stderr:\n{err2}");
    assert!(out2.trim().is_empty(), "no engine: native runs:\n{out2}");
}

/// A batched `tokenade search "q1" "q2"` resets the count of single searches,
/// so the nudge that follows counts from the batch, not from the session start.
#[test]
fn search_batch_resets_the_single_search_count() {
    let h = TempHome::new("search-batch-reset");
    let state = h.path().join("ws-state");
    let state = state.to_str().unwrap();
    let envs = [
        ("TOKENADE_ENGINE_BUDGET", "0"),
        ("TOKENADE_WEBSEARCH_STATE_DIR", state),
        ("TOKENADE_SESSION", "sess-search-batch"),
    ];
    let single = |q: &str| run_with_env(&["search", q], h.path(), &envs);
    let (_, err, _) = single("first query");
    assert!(!err.contains("single web search"), "{err}");
    // No engine answers, so the batch fails; it still counts as a batch.
    let (out, err, _) = run_with_env(&["search", "q one", "q two"], h.path(), &envs);
    assert!(
        out.contains("\"q one\"") && out.contains("\"q two\""),
        "batch:\n{out}\n{err}"
    );
    let (_, err, _) = single("after the batch");
    assert!(
        !err.contains("single web search"),
        "the batch reset the count:\n{err}"
    );
    let (_, err, _) = single("again");
    assert!(
        err.contains("2nd single web search"),
        "counted from the batch, not from the first query:\n{err}"
    );
}
