//! **A FictionBook has its own vocabulary, and the ODF walker did not know it.**
//!
//! FB2 was rendered through the OpenDocument table-aware stripper, whose
//! block boundaries are `text:p`, `table:table-cell`… — none of FB2's. Every
//! FB2 element therefore ran into its neighbour, and the text carried words
//! the book does not have (measured 2026-10-04 on a hand-built book):
//! `sfAdaLovelaceThe Analytical EngineAn annotation…` for the description,
//! `turns,and every cog` for two verses, `PartCount` / `Mill1` / `Store1000`
//! for a table. No fb2 file was in the documents corpus, so no instrument saw
//! it.
//!
//! This walk knows the format (FictionBook 2.0 schema): `<p>` and `<v>` are
//! lines, a `<stanza>` / `<section>` / `<epigraph>` / `<cite>` is a block, a
//! section `<title>` is a heading at its depth, a table is a markdown table,
//! and author name parts are words of one name.

use super::markup_marks::decode_entities;
use tk_base::regexes::re;

/// Elements whose end closes a LINE.
const LINE_ENDS: &[&str] = &[
    "p",
    "v",
    "subtitle",
    "text-author",
    "date",
    "book-title",
    "author",
];
/// CODES, not text from the book: `prose`, `en` served at the head of the reading.
const CODES: &[&str] = &["genre", "lang", "src-lang"];
/// Elements whose end closes a BLOCK (blank line after).
const BLOCK_ENDS: &[&str] = &[
    "stanza",
    "section",
    "epigraph",
    "cite",
    "poem",
    "annotation",
    "title-info",
    "publish-info",
    "empty-line",
];

pub(super) fn render(xml: &str) -> String {
    // The prologue, comments and CDATA are not elements of the book.
    let xml = re(r"(?s)<\?.*?\?>|<!--.*?-->|<!\[CDATA\[.*?\]\]>").replace_all(xml, " ");
    let tok = re(r#"(?s)<(/?)([\w:.-]+)([^>]*?)(/?)>|([^<]+)"#);
    let mut walk = Fb2Walk::default();
    for c in tok.captures_iter(&xml) {
        match c.get(5) {
            Some(text) => walk.text(text.as_str()),
            None => walk.tag(&c[2], &c[3], &c[1] == "/", &c[4] == "/"),
        }
    }
    walk.finish()
}

/// The walk's state between two tokens of the book.
#[derive(Default)]
struct Fb2Walk {
    out: String,
    line: String,
    // Section depth, and whether we are inside a <title> (whose <p>s are one heading).
    depth: usize,
    in_title: usize,
    title: Vec<String>,
    row: Option<Vec<String>>,
    rows: Vec<(Vec<String>, bool)>,
    header_row: bool,
    poem: usize,
    // Links and notes: `<a l:href="https://…">`, and the call
    // `<a l:href="#n1" type="note">[1]</a>` of a note stored in the
    // `<body name="notes">` — rendered `[text](url)`, `[^1]` and `[^1]: …`
    // like those of a `.docx` (2026-10-04: `See the site`, `note[1]`,
    // `## 1` at the end of the book).
    link: Option<(usize, String)>,
    in_call: bool,
    calls: std::collections::HashMap<String, usize>,
    notes: Vec<(usize, String)>,
    in_notes_body: bool,
    note_open: Option<(usize, usize)>,
    codes: usize,
}

fn attr(attrs: &str, name: &str) -> Option<String> {
    re(&format!(r#"(?:^|\s)(?:\w+:)?{name}="([^"]*)""#))
        .captures(attrs)
        .map(|m| m[1].to_string())
}

impl Fb2Walk {
    fn flush_line(&mut self) {
        let t = self.line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !t.is_empty() {
            self.out.push_str(&t);
            self.out.push('\n');
        }
        self.line.clear();
    }

    fn blank_before(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with("\n\n") {
            self.out.push('\n');
        }
    }

    fn text(&mut self, raw: &str) {
        if self.in_call || self.codes > 0 {
            return;
        }
        let text = decode_entities(raw);
        match (&mut self.row, self.in_title > 0) {
            (Some(r), _) => {
                if let Some(cell) = r.last_mut() {
                    cell.push_str(&text);
                }
            }
            (None, true) => match self.title.last_mut() {
                Some(part) => part.push_str(&text),
                None => self.title.push(text),
            },
            (None, false) => self.line.push_str(&text),
        }
    }

    fn tag(&mut self, raw_name: &str, attrs: &str, closing: bool, self_closing: bool) {
        let name = raw_name.rsplit(':').next().unwrap_or("");
        match (name, closing) {
            (n, false) if CODES.contains(&n) && !self_closing => self.codes += 1,
            (n, true) if CODES.contains(&n) => self.codes = self.codes.saturating_sub(1),
            ("body", false) => {
                self.in_notes_body =
                    matches!(attr(attrs, "name").as_deref(), Some("notes" | "comments"))
            }
            ("a", false) if !self_closing => self.open_link(attrs),
            ("a", true) => self.close_link(),
            ("section", false) => self.open_section(attrs),
            ("section", true) => self.close_section(),
            ("poem", false) => self.poem += 1,
            ("poem", true) => {
                self.poem = self.poem.saturating_sub(1);
                self.flush_line();
                self.blank_before();
            }
            ("title", false) => {
                self.flush_line();
                self.blank_before();
                self.in_title += 1;
                self.title.clear();
            }
            ("title", true) => self.close_title(),
            // Inside a title its paragraphs are parts of ONE heading.
            ("p", false) if self.in_title > 0 => self.title.push(String::new()),
            ("tr" | "th" | "td" | "table", _) => self.table_tag(raw_name, name, closing),
            _ => self.boundary(name, closing, self_closing),
        }
    }

    fn open_link(&mut self, attrs: &str) {
        let href = attr(attrs, "href").unwrap_or_default();
        if attr(attrs, "type").as_deref() == Some("note") {
            if let Some(id) = href.strip_prefix('#') {
                let n = self.calls.len() + 1;
                let n = *self.calls.entry(id.to_string()).or_insert(n);
                self.line.push_str(&format!("[^{n}]"));
                self.in_call = true;
            }
        } else if super::markup_marks::has_scheme(&href) && self.row.is_none() && self.in_title == 0
        {
            self.link = Some((self.line.len(), href));
        }
    }

    fn close_link(&mut self) {
        self.in_call = false;
        if let Some((at, url)) = self.link.take() {
            let text = self.line.get(at..).unwrap_or("").trim().to_string();
            if !text.is_empty() {
                self.line.truncate(at);
                self.line.push_str(&format!("[{text}]({url})"));
            }
        }
    }

    fn open_section(&mut self, attrs: &str) {
        self.flush_line();
        // A section called from the notes body becomes a note.
        if self.in_notes_body && self.note_open.is_none() {
            if let Some(&n) = attr(attrs, "id").and_then(|id| self.calls.get(&id)) {
                self.note_open = Some((n, self.out.len()));
            }
        }
        self.depth += 1;
    }

    fn close_section(&mut self) {
        if self.note_open.is_none() || self.depth != 1 {
            self.depth = self.depth.saturating_sub(1);
            self.flush_line();
            self.blank_before();
            return;
        }
        self.depth = 0;
        self.flush_line();
        if let Some((n, at)) = self.note_open.take() {
            let body: Vec<&str> = self.out[at..]
                .lines()
                .filter(|l| !l.starts_with('#'))
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            self.notes.push((n, body.join(" ")));
            self.out.truncate(at);
        }
    }

    fn close_title(&mut self) {
        self.in_title = self.in_title.saturating_sub(1);
        let t = self
            .title
            .iter()
            .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" — ");
        if !t.is_empty() {
            // A poem's title sits one level under its section.
            let level = (self.depth + 1 + self.poem.min(1)).min(6);
            self.out.push_str(&format!("{} {t}\n\n", "#".repeat(level)));
        }
        self.title.clear();
    }

    fn table_tag(&mut self, raw_name: &str, name: &str, closing: bool) {
        match (name, closing) {
            ("tr", false) => self.row = Some(Vec::new()),
            ("th" | "td", false) => {
                self.header_row |= raw_name == "th";
                if let Some(r) = self.row.as_mut() {
                    r.push(String::new());
                }
            }
            ("tr", true) => {
                if let Some(r) = self.row.take() {
                    self.rows.push((r, std::mem::take(&mut self.header_row)));
                }
            }
            ("table", true) => {
                self.flush_line();
                self.blank_before();
                self.out
                    .push_str(&markdown_table(&std::mem::take(&mut self.rows)));
                self.out.push('\n');
            }
            _ => {}
        }
    }

    /// Images, name parts, and the elements whose end closes a line or a block.
    fn boundary(&mut self, name: &str, closing: bool, self_closing: bool) {
        match (name, closing) {
            ("image", _) if self_closing || !closing => {
                self.flush_line();
                self.out.push_str(&crate::markdown::image_marker(None));
                self.out.push('\n');
            }
            ("first-name" | "middle-name" | "last-name" | "nickname", true) => self.line.push(' '),
            (n, true) if LINE_ENDS.contains(&n) => self.flush_line(),
            (n, true) if BLOCK_ENDS.contains(&n) => {
                self.flush_line();
                if !self.out.ends_with("\n\n") && !self.out.is_empty() {
                    self.out.push('\n');
                }
            }
            ("empty-line", false) if self_closing => {
                self.flush_line();
                self.out.push('\n');
            }
            _ => {}
        }
    }

    fn finish(mut self) -> String {
        self.flush_line();
        if !self.notes.is_empty() {
            self.notes.sort_by_key(|(n, _)| *n);
            let lines: Vec<String> = self
                .notes
                .iter()
                .map(|(n, t)| format!("[^{n}]: {t}"))
                .collect();
            self.out.push_str(&format!(
                "\n## {}\n{}\n",
                super::notes_pages::NOTE_SECTIONS[0],
                lines.join("\n")
            ));
        }
        let collapsed = re(r"\n{3,}").replace_all(&self.out, "\n\n");
        collapsed.trim().to_string() + "\n"
    }
}

fn markdown_table(rows: &[(Vec<String>, bool)]) -> String {
    let cell = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace('|', "\\|")
    };
    let width = rows.iter().map(|(r, _)| r.len()).max().unwrap_or(0);
    let mut out = String::new();
    for (i, (r, _)) in rows.iter().enumerate() {
        let cells: Vec<String> = (0..width)
            .map(|k| cell(r.get(k).map_or("", String::as_str)))
            .collect();
        out.push_str(&format!("| {} |\n", cells.join(" | ")));
        if i == 0 {
            out.push_str(&format!("|{}\n", " --- |".repeat(width)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every boundary in the two tables keeps two neighbours apart: a line
    /// end on its own line, a block end with a blank line after it.
    #[test]
    fn every_listed_element_ends_its_line_or_block() {
        for name in LINE_ENDS.iter().chain(BLOCK_ENDS) {
            let xml = format!("<FictionBook><body><{name}>alpha</{name}><{name}>beta</{name}></body></FictionBook>");
            let out = render(&xml);
            assert!(
                out.contains("alpha\n") && !out.contains("alphabeta"),
                "{name}: {out:?}"
            );
            if BLOCK_ENDS.contains(name) {
                assert!(out.contains("alpha\n\nbeta"), "{name} is a block: {out:?}");
            }
        }
    }

    /// A link keeps its address, a note call reads `[^1]` and its section of
    /// the notes body becomes `[^1]: …`; genre and language codes are not
    /// prose.
    #[test]
    fn links_and_notes_read_as_in_a_word_document() {
        let xml = r##"<FictionBook xmlns:l="http://www.w3.org/1999/xlink"><description><title-info><genre>prose</genre><book-title>Engine</book-title><lang>en</lang></title-info></description><body><section><title><p>One</p></title><p>See <a l:href="https://example.com/fb">the site</a> and a note<a l:href="#n1" type="note">[1]</a> here, <a l:href="#n1" type="note">[1]</a> again.</p></section></body><body name="notes"><section id="n1"><title><p>1</p></title><p>NOTE body text.</p></section><section id="n9"><p>Uncalled.</p></section></body></FictionBook>"##;
        let out = render(xml);
        assert!(out.starts_with("Engine\n"), "{out}");
        assert!(
            out.contains("See [the site](https://example.com/fb) and a note[^1] here, [^1] again."),
            "{out}"
        );
        assert!(out.contains("## Footnotes\n[^1]: NOTE body text."), "{out}");
        assert!(
            out.contains("Uncalled.") && !out.contains("## 1\n"),
            "{out}"
        );
    }

    /// Headings by depth (a poem's one level down), verses, an image, a
    /// table with an escaped pipe, author name parts, an empty line.
    #[test]
    fn structure_renders_headings_tables_and_blocks() {
        let xml = r##"<?xml version="1.0"?><FictionBook><description><title-info><author><first-name>Ada</first-name><last-name>Lovelace</last-name></author><lang/></title-info></description><body><section><title><p>Part</p><p>One</p></title><section><title><p>Deep</p></title><poem><title><p>Ode</p></title><stanza><v>a line</v><v>b line</v></stanza></poem><empty-line/><p>Text <image l:href="#i"/> more</p><table><tr><th>K</th><th>V|x</th></tr><tr><td>1</td></tr></table><epigraph><p>epi</p><text-author>Me</text-author></epigraph></section></section><!-- c --></body></FictionBook>"##;
        let want = "Ada Lovelace\n\n## Part — One\n\n### Deep\n\n#### Ode\n\na line\nb line\n\nText\n[image]\nmore\n\n| K | V\\|x |\n| --- | --- |\n| 1 |  |\n\nepi\nMe\n";
        assert_eq!(render(xml), want);
    }

    /// A title written without `<p>` is still the heading; an empty title
    /// prints no bare `#`.
    #[test]
    fn a_title_without_paragraphs_is_still_a_heading_and_an_empty_one_is_dropped() {
        let out = render("<FictionBook><body><section><title>Bare title</title><p>x</p></section><section><title><p> </p></title><p>y</p></section></body></FictionBook>");
        assert!(out.contains("## Bare title\n"), "{out}");
        assert!(!out.contains("## \n") && !out.contains("##\n"), "{out}");
    }

    /// A note call whose target is not `#id`, a scheme-less link and a link
    /// with no text all leave the prose as it was — no `[^n]`, no `[](url)`.
    #[test]
    fn links_that_cannot_be_rendered_leave_their_text_alone() {
        let xml = r##"<FictionBook xmlns:l="x"><body><p>a<a l:href="n1" type="note">[1]</a> b <a l:href="#anchor">inner</a> c <a l:href="https://e.com/x"> </a>d</p></body></FictionBook>"##;
        let out = render(xml);
        assert!(out.contains("a[1] b inner c d"), "{out}");
        assert!(!out.contains("[^") && !out.contains("](https"), "{out}");
    }
}
