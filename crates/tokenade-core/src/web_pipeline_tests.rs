// The tests of `crate::web_pipeline` that need a private stash or a loopback
// server. Spliced by `include!` from `web_pipeline.rs`: the same module, so
// the same private access.

#[cfg(test)]
mod routes {
    use super::*;
    use std::io::{Read, Write};

    /// A private stash and redaction ledger, and no proxy between us and
    /// loopback. Holds `ENV_LOCK` for the test.
    fn isolated(label: &str) -> (crate::platform::ScopedEnv, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "tokenade-web-pipeline-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut env = crate::platform::ScopedEnv::new();
        env.set("TOKENADE_STASH_DIR", dir.join("stash"))
            .set("TOKENADE_REDACT_LEDGER", dir.join("redact.jsonl"))
            .set("NO_PROXY", "*");
        for k in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
            env.unset(k);
        }
        (env, dir)
    }

    /// Words drawn by a fixed LCG: lines unique in their SHAPE, so no
    /// template fold gets to them before the pass under test.
    fn varied_line(seed: &mut u64, words: usize) -> String {
        const W: &[&str] = &[
            "harbour", "lantern", "quarry", "meridian", "bramble", "cormorant", "aqueduct",
            "windlass", "saffron", "gantry", "fenland", "obsidian", "vellum", "sluice", "kestrel",
        ];
        let mut s = String::new();
        for _ in 0..words {
            *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            s.push_str(W[(*seed >> 33) as usize % W.len()]);
            s.push(' ');
        }
        s
    }

    /// The JSON outline shows the shape and the FIRST record; the raw body
    /// is stashed and named, so the other records stay reachable. A JSON too
    /// small to lose anything gets no stash note.
    #[test]
    fn a_json_outline_stashes_the_records_it_does_not_show() {
        let (_env, dir) = isolated("json");
        let rows: Vec<serde_json::Value> = (0..300)
            .map(|i| serde_json::json!({ "id": i, "name": format!("record-{i}"), "city": "Lyon" }))
            .collect();
        let body = serde_json::to_string(&rows).unwrap();
        let out = distill_page(&body, "https://api.example.test/items", Some("application/json"));
        assert_eq!(out.source, Source::JsonOutline);
        let line = out
            .md
            .lines()
            .find(|l| l.contains("[full JSON stashed: "))
            .unwrap_or_else(|| panic!("no stash note:\n{}", out.md));
        let path = line
            .split("[full JSON stashed: ")
            .nth(1)
            .and_then(|r| r.split(" · ").next())
            .unwrap();
        assert!(std::fs::read_to_string(path).unwrap().contains("record-299"));

        let small = distill_page("{\"a\":1}", "https://api.example.test/one", Some("application/json"));
        assert_eq!(small.source, Source::JsonOutline);
        assert!(!small.md.contains("full JSON stashed"), "{}", small.md);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An SPA shell whose text sits in an inline state object: the scripts
    /// are run, and their harvest replaces the empty extraction.
    #[test]
    fn an_spa_shell_is_read_from_the_state_its_scripts_leave() {
        let (_env, dir) = isolated("spa");
        let mut seed = 11u64;
        let paras: Vec<String> = (0..150).map(|i| format!("{}fact{i}.", varied_line(&mut seed, 14))).collect();
        let html = format!(
            "<html><body><div id=\"root\"></div><script>window.__INITIAL_STATE__ = {{ article: {{ body: {} }} }};</script></body></html>",
            serde_json::to_string(&paras.join(" ")).unwrap()
        );
        let out = distill_page(&html, "https://app.example.test/article/9", Some("text/html"));
        assert_eq!(out.source, Source::JsHarvest, "{}", out.md);
        assert!(out.md.contains("fact149."), "{}", out.md);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A harvest that does not clearly beat the extraction does not replace
    /// it: the page keeps what the markup said.
    #[test]
    fn a_thin_harvest_does_not_displace_the_extraction() {
        let (_env, dir) = isolated("thin-spa");
        let html = "<html><body><p>Please enable JavaScript to continue.</p><script>window.__INITIAL_STATE__ = { article: { body: \"A short harvested sentence that is real prose, and one more clause for length.\" } };</script></body></html>";
        let out = distill_page(html, "https://app.example.test/article/3", Some("text/html"));
        assert_ne!(out.source, Source::JsHarvest, "{}", out.md);
        assert!(out.md.contains("enable JavaScript"), "{}", out.md);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Serve `feed` at every path on loopback, for the life of the process.
    fn serve_feed(feed: &'static str) -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut sock in listener.incoming().flatten() {
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/rss+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    feed.len()
                );
                let _ = sock.write_all(head.as_bytes());
                let _ = sock.write_all(feed.as_bytes());
            }
        });
        port
    }

    /// A feed rich enough to pass the readers' thin-parse floor.
    fn feed() -> &'static str {
        static FEED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        FEED.get_or_init(|| {
            let mut seed = 3u64;
            let items: String = (0..5)
                .map(|i| {
                    format!(
                        "<item><title>Loopback post {i}</title><link>http://127.0.0.1/p{i}</link>\
                         <pubDate>Mon, 0{} Dec 2026 10:00:00 GMT</pubDate><description>{}</description></item>",
                        i + 1,
                        varied_line(&mut seed, 40)
                    )
                })
                .collect();
            format!("<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>Local blog</title>{items}</channel></rss>")
        })
    }

    fn shell_declaring(feed_url: &str) -> String {
        format!(
            "<html><head><link rel=\"alternate\" type=\"application/rss+xml\" href=\"{feed_url}\"></head>\
             <body><p>Please enable JavaScript to continue.</p></body></html>"
        )
    }

    /// A shell that declares a feed is read from it — and the note says WHICH
    /// substitution it is: the site's latest for a site index, the page's own
    /// items for a page-scoped feed. An article declaring the site-wide feed
    /// is not answered with it.
    #[test]
    fn an_empty_page_is_answered_from_the_feed_it_declares() {
        let (_env, dir) = isolated("feed");
        let port = serve_feed(feed());
        let base = format!("http://127.0.0.1:{port}");

        let feed = format!("{base}/feed.xml");
        let out = distill_page(&shell_declaring(&feed), &format!("{base}/"), Some("text/html"));
        assert_eq!(out.source, Source::FeedDiscovered(feed.clone()), "{}", out.md);
        assert!(out.md.contains("site's LATEST items") && out.md.contains("Loopback post 0"), "{}", out.md);

        let scoped = format!("{base}/people/ana.rss");
        let out = distill_page(&shell_declaring(&scoped), &format!("{base}/people/ana"), Some("text/html"));
        assert_eq!(out.source, Source::FeedDiscovered(scoped), "{}", out.md);
        assert!(out.md.contains("this page's own items"), "{}", out.md);

        let out = distill_page(&shell_declaring(&feed), &format!("{base}/2026/12/some-article"), Some("text/html"));
        assert!(!matches!(out.source, Source::FeedDiscovered(_)), "{}", out.md);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
