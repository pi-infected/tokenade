//! The block walk of [`super::compact_capped`]: one method per kind of block,
//! tried in order on each line.

use super::*;
use std::fmt::Write;

pub(super) struct BlockWalk<'a> {
    lines: &'a [&'a str],
    caps: Caps,
    out: String,
    i: usize,
    list_run: usize,
    list_indent: usize,
    badge_run: usize,
    blank_run: usize,
}

impl<'a> BlockWalk<'a> {
    pub(super) fn new(lines: &'a [&'a str], caps: Caps, start: usize, capacity: usize) -> Self {
        BlockWalk {
            lines,
            caps,
            out: String::with_capacity(capacity),
            i: start,
            list_run: 0,
            list_indent: 0,
            badge_run: 0,
            // Document start (and the line after YAML front-matter) is a block
            // boundary, so an indented code run may open on the first content line.
            blank_run: 1,
        }
    }

    /// Walk up to `stop` (the link-reference block) or the end.
    pub(super) fn run(mut self, stop: Option<usize>) -> String {
        while self.i < self.lines.len() {
            if let Some(stop) = stop {
                if self.i >= stop {
                    break;
                }
            }
            self.step();
        }
        self.out
    }

    fn step(&mut self) {
        let line = self.lines[self.i];
        let trim = line.trim_start();
        if self.fenced_code()
            || self.indented_code()
            || self.html_comment(trim)
            || self.dropped_html(trim)
            || self.summarised_html(trim)
            || self.badge(line, trim)
        {
            return;
        }
        self.text_line(line);
    }

    /// After a code block: every run resets, and the next line is at a block
    /// boundary.
    fn after_code(&mut self, body_end: usize) {
        self.i = body_end + 1;
        self.list_run = 0;
        self.badge_run = 0;
        self.blank_run = 1;
    }

    fn copy_lines(&mut self, from: usize, to: usize) {
        for l in &self.lines[from..=to] {
            self.out.push_str(l);
            self.out.push('\n');
        }
    }

    /// 2. Fenced code block.
    fn fenced_code(&mut self) -> bool {
        let i = self.i;
        let Some((marker, lang, body_end, lines_in_body)) = fenced_code_at(self.lines, i) else {
            return false;
        };
        // Short language alias — every fence label costs a few
        // tokens; `javascript` is 2 tokens, `js` is 1. Long-form
        // doc files (READMEs with 40+ code fences) save the
        // bracket-density tier through these aliases.
        let short_lang = canonical_fence_lang(lang);
        if lines_in_body > self.caps.code_block {
            let _ = write!(
                self.out,
                "{marker}{short_lang}\n[code block elided: {lines_in_body} lines]\n{marker}\n"
            );
        } else if short_lang == lang {
            // Rewrite just the opening fence to use the short label;
            // copy the body and closing fence verbatim.
            self.copy_lines(i, body_end);
        } else {
            let _ = writeln!(self.out, "{marker}{short_lang}");
            self.copy_lines(i + 1, body_end);
        }
        self.after_code(body_end);
        true
    }

    /// 2b. Indented code (CommonMark: 4 spaces or a tab). RAG `classify`
    /// already flags these as `has_code`; the elider only saw fences, so a
    /// 50-line indented sample was delivered whole — the same hole `~~~`
    /// had before `fence_marker`. Nested list items (`    - foo`) and a
    /// list-item continuation (indented, no blank after the bullet) are
    /// not code: only open after a blank, and never while a list is open.
    fn indented_code(&mut self) -> bool {
        if !(self.list_run == 0 && self.blank_run > 0) {
            return false;
        }
        let Some((body_end, lines_in_body)) = indented_code_at(self.lines, self.i) else {
            return false;
        };
        if lines_in_body > self.caps.code_block {
            let _ = writeln!(self.out, "[code block elided: {lines_in_body} lines]");
        } else {
            self.copy_lines(self.i, body_end);
        }
        self.after_code(body_end);
        true
    }

    /// 3. HTML comment block.
    fn html_comment(&mut self, trim: &str) -> bool {
        if !trim.starts_with("<!--") {
            return false;
        }
        let lines = self.lines;
        let mut j = self.i;
        while j < lines.len() && !lines[j].contains("-->") {
            j += 1;
        }
        self.i = (j + 1).min(lines.len());
        true
    }

    /// 4. Decorative HTML block — drop wholesale.
    fn dropped_html(&mut self, trim: &str) -> bool {
        if !DROPPED_HTML_BLOCKS.iter().any(|t| trim.starts_with(t)) {
            return false;
        }
        let (lines, i) = (self.lines, self.i);
        // Self-closed on one line (`<iframe … />` or inline `</tag>`):
        // there is no closer on a later line — the forward scan used to
        // run to EOF and silently delete the REST OF THE DOCUMENT.
        let closer = trim.split(['<', '>']).find(|s| !s.is_empty()).map(|s| {
            let name = s.split_whitespace().next().unwrap_or(s);
            format!("</{name}>")
        });
        let self_contained =
            trim.ends_with("/>") || closer.as_deref().is_some_and(|c| trim.contains(c));
        // Only the opening line, unless a closer comes on a later line.
        let mut j = i;
        if let Some(c) = closer.filter(|_| !self_contained) {
            j = i + 1;
            while j < lines.len() && !lines[j].contains(&c) {
                j += 1;
            }
            if j == lines.len() {
                // Unclosed block: drop only the opening line rather
                // than everything below it.
                j = i;
            }
        }
        self.i = (j + 1).min(lines.len());
        true
    }

    /// 5. Summarised HTML block — keep `<summary>` content from `<details>`,
    ///    drop the rest.
    fn summarised_html(&mut self, trim: &str) -> bool {
        let Some((open_tag, close_tag)) = SUMMARISED_HTML_BLOCKS
            .iter()
            .find(|(o, _)| trim.starts_with(o))
        else {
            return false;
        };
        let (lines, i) = (self.lines, self.i);
        let (j, summary_text) = scan_summarised_block(lines, i, close_tag);
        let tag_name = open_tag.trim_start_matches('<').trim_end_matches(' ');
        // **A table is data.** Measured 2026-10-02 over this machine's
        // markdown: 1 792 raw `<table>` blocks in 783 files, 955 of them
        // carrying 15+ words — a printer driver's Linux/Mac/Windows ×
        // Ethernet/USB/Serial matrix among them — every one delivered as
        // `[table: collapsed]`. Rendered as a markdown table when its cells
        // hold text; a table of logos (no cell text) keeps the marker.
        if *open_tag == "<table" {
            let end = j.min(lines.len().saturating_sub(1));
            if let Some(md) = html_table_to_markdown(&lines[i..=end].join("\n")) {
                self.out.push_str(&md);
                self.out.push('\n');
                self.i = (j + 1).min(lines.len());
                return true;
            }
        }
        // Say how much: a bare `collapsed` gave a reader no way to judge
        // whether to go and read the block.
        let hidden = j.min(lines.len().saturating_sub(1)).saturating_sub(i) + 1;
        let summary = if summary_text.is_empty() {
            "collapsed".to_string()
        } else {
            summary_text
        };
        let _ = writeln!(
            self.out,
            "[{tag_name}: {summary} — {hidden} line(s) not shown]"
        );
        self.i = (j + 1).min(lines.len());
        true
    }

    /// 6. Badge-cluster collapsing. A line is a "badge line" when it's
    ///    dominated by `[![...]](...)`, raw `<img>` tags, or shields.io
    ///    URLs. Multiple in a row collapse to one marker.
    fn badge(&mut self, line: &str, trim: &str) -> bool {
        if is_badge_line(line) {
            self.badge_run += 1;
            if self.badge_run == 1 {
                self.out.push_str("[badges: …]\n");
            }
            self.i += 1;
            return true;
        }
        if !trim.is_empty() {
            self.badge_run = 0;
        }
        false
    }

    fn text_line(&mut self, line: &str) {
        // 7. Strip remaining inline HTML wrappers (<p>, <br>, <sub>, <a>, …)
        //    that aren't structural — keep text inside.
        let processed = transform_inline_images(line);
        let processed = strip_inline_html(&processed);

        if self.list_cut(&processed) {
            self.i += 1;
            return;
        }

        // 9. Blank-line collapse: ≥2 blank runs → 1 blank.
        if processed.trim().is_empty() {
            self.blank_run += 1;
            if self.blank_run <= 1 {
                self.out.push('\n');
            }
            self.i += 1;
            return;
        }
        // An ATX heading is a leaf block: the next indented run is code,
        // even with no blank line (CommonMark). A list continuation is not
        // — `list_run` stays non-zero and the opener above stays shut.
        self.blank_run = usize::from(is_atx_heading(&processed));

        self.out.push_str(&processed);
        self.out.push('\n');
        self.i += 1;
    }

    /// 8. List capping. `true` when this line is past the cap and dropped.
    fn list_cut(&mut self, processed: &str) -> bool {
        let Some(indent) = list_marker(processed) else {
            if !processed.trim().is_empty() {
                self.list_run = 0;
            }
            return false;
        };
        if self.list_run == 0 || indent != self.list_indent {
            self.list_run = 0;
            self.list_indent = indent;
        }
        self.list_run += 1;
        if self.list_run <= self.caps.list {
            return false;
        }
        if self.list_run == self.caps.list + 1 {
            // Count what the cut hides: the rest of this run, at this
            // indent, across blank lines — the same run the loop sees.
            let hidden = self.lines[self.i..]
                .iter()
                .take_while(|l| l.trim().is_empty() || list_marker(l).is_some_and(|d| d >= indent))
                .filter(|l| list_marker(l) == Some(indent))
                .count();
            self.out.push_str(&" ".repeat(indent));
            let _ = writeln!(
                self.out,
                "- … list continues ({hidden} more item(s) elided) …"
            );
        }
        true
    }
}

/// From the opening line `i`, find the line that closes a summarised block
/// and the text of its `<summary>`.
fn scan_summarised_block(lines: &[&str], i: usize, close_tag: &str) -> (usize, String) {
    // The opening line is searched too: `<details><summary>…</summary>`
    // on ONE line is the common way to write it, and starting at
    // `i + 1` lost the title — measured 2026-10-02 on an internal
    // document, whose `<summary>` title was delivered as
    // `[details: collapsed]`.
    let mut j = i;
    let mut summary_text = String::new();
    while j < lines.len() {
        let t = lines[j].trim();
        let t = t.find("<summary").map_or(t, |at| &t[at..]);
        if t.starts_with("<summary") {
            // Pull text between <summary…> and </summary>.
            if let Some(start) = t.find('>') {
                let rest = &t[start + 1..];
                let end = rest.find("</summary>").unwrap_or(rest.len());
                let extracted = strip_inline_html(&rest[..end]);
                if !extracted.trim().is_empty() {
                    summary_text = extracted.trim().to_string();
                }
            }
        }
        // Stops ON the closing line — the opening one included, so a
        // block written on a single line swallows nothing after it.
        if lines[j].contains(close_tag) {
            break;
        }
        j += 1;
    }
    (j, summary_text)
}
