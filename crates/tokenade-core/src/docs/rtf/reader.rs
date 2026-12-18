//! **The RTF reader proper**: one pass over the document's tokens, one method
//! per kind (`{`, `}`, `\…`, text). Split out of `rtf.rs`, whose
//! `extract_rtf` was this state machine written as a single 480-line loop.

use super::*;

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

/// The state of one pass over an RTF document. One method per kind of token
/// (`{`, `}`, `\…`, text), so that each rule sits next to the state it reads.
pub(super) struct RtfReader {
    out: String,
    // **A note is not a word of the sentence that calls it.**
    //
    // RTF writes the WHOLE note at the place of its call, like
    // OpenDocument: `…carries the argument.{\*\footnote \chftn
    // NOTE-BASSE…}`. The reader therefore rendered it in the middle of the body, separated from the
    // last word by the single tab the group contains — so a
    // sentence cut in two with nothing saying where it resumes, when the
    // `.docx` and the `.odt` of the same source store it at the end of the text. What
    // the text emits is routed here, and the two classes are separated by what
    // the document DECLARES: `\ftnalt` says « endnote ».
    notes: [String; 2],
    note_depth: i32,
    note_kind: usize,
    note_count: [usize; 2],
    // `\super`/`\sub` until `\nosupersub` or the group closes: (group depth,
    // marker, already decided). The marker goes before the first character
    // unless that is a letter — the web reader's rule (`raised_and_lowered`):
    // `1648{\super 1}` read `16481`, a year the document never printed.
    raised: Option<(i32, char, bool)>,
    // Text that Word does not display — hidden (`\v`) or deleted under tracked
    // changes (`\deleted`) — up to `\v0`/`\deleted0`/`\plain` or the
    // end of the group that opened it: dropped as in `.docx`/`.odt`/`.doc`. The
    // line ends stay, so as not to weld two paragraphs.
    unseen: Option<i32>,
    // `\ucN` — how many fallback units follow each `\uN`. 1 is the spec's
    // default and what LibreOffice writes.
    uc_count: usize,
    in_row: bool,
    // Right edges of the current row's cells, declared by `\cellxN` after
    // `\trowd` (before or after the cells' text, depending on the writer).
    cell_edges: Vec<i64>,
    list_marker_at: Option<usize>,
    para_start: Option<usize>,
    heading_style: std::collections::HashMap<u32, usize>,
    pending_link: Option<String>,
    pending_copy: bool,
    // (depth of the result group, start of the text, address, inside a note).
    link_open: Option<(i32, usize, String, bool)>,
    // Depth of nested groups we are skipping (0 = emitting).
    skip_depth: i32,
    depth: i32,
}

impl RtfReader {
    pub(super) fn new(src: &str) -> Self {
        RtfReader {
            out: String::new(),
            notes: Default::default(),
            note_depth: 0,
            note_kind: 0,
            note_count: [0; 2],
            raised: None,
            unseen: None,
            uc_count: 1,
            in_row: false,
            cell_edges: Vec::new(),
            list_marker_at: None,
            para_start: Some(0),
            heading_style: heading_styles(src),
            pending_link: None,
            pending_copy: false,
            link_open: None,
            skip_depth: 0,
            depth: 0,
        }
    }

    fn emit(&mut self, ch: char) {
        if self.unseen.is_some() && ch != '\n' {
        } else if self.note_depth > 0 {
            // A note's body starts with its own `\chftn` and a
            // space: under `[^1]: `, that whitespace is not text.
            let note = &mut self.notes[self.note_kind];
            if !(ch.is_whitespace() && note.ends_with(": ")) {
                note.push(ch)
            }
        } else {
            self.out.push(ch)
        }
    }

    /// `emit` while not inside a skipped group.
    fn emit_shown(&mut self, ch: char) {
        if self.skip_depth == 0 {
            self.emit(ch);
        }
    }

    pub(super) fn read(&mut self, chars: &mut Chars) {
        while let Some(c) = chars.next() {
            match c {
                '{' => self.open_group(chars),
                '}' => self.close_group(),
                '\\' => self.escape(chars),
                '\n' | '\r' => {} // raw newlines are formatting, not content
                _ => self.text(c),
            }
        }
    }

    fn open_group(&mut self, chars: &Chars) {
        self.depth += 1;
        if self.skip_depth > 0 {
            return;
        }
        // Look ahead for a destination group we must drop entirely.
        // 24 and not 12: `\*\footnote` is 11 characters, and it is
        // the `\ftnalt` that FOLLOWS which distinguishes an endnote from a
        // footnote. A window that stops at the name of the
        // destination cannot read what qualifies it.
        let probe: String = chars.clone().take(24).collect();
        // **`\\*` says « ignorable destination », and one of them is
        // CONTENT.** LibreOffice writes the footnote
        // `{\\*\\footnote …}` and the endnote `{\\*\\footnote \\ftnalt …}`,
        // so the generic rule took both of them away. MEASURED on
        // 2026-09-11 on a source converted into the three formats:
        // `notes.odt` and `notes.docx` return their five needles,
        // `notes.rtf` returned TWO — the footnote and the
        // endnote were missing, exactly as they were missing from `.docx` before
        // its notes fix. Third format, same defect: a part the body
        // does not name.
        const CONTENT_DESPITE_THE_STAR: [&str; 1] = ["\\*\\footnote"];
        // `\\pict` is NOT in this list: `rtf_pictures_as_marks` has
        // already replaced each `{\\pict …}` group with its mark before
        // this reader starts, so the entry would no longer decide anything.
        // `\\header…`/`\\footer…` (and their l/r/f page variants): page
        // furniture, left out of `.docx` and `.odt` for that reason
        // (`notes_pages`); served here alone, the same document read
        // `CONFIDENTIAL header` / `Page footer text` above its title.
        const DESTINATIONS: [&str; 9] = [
            "\\header",
            "\\footer",
            "\\*",
            "\\fonttbl",
            "\\colortbl",
            "\\stylesheet",
            "\\info",
            "\\object",
            "\\themedata",
        ];
        // Only ever ARM the skip at a real nesting level; `depth == 0`
        // here would mean "not skipping" and leak the destination.
        // (`depth` was just incremented and is floored at 0 on close, so it
        // is at least 1 here.)
        let depth = self.depth;
        let keep_anyway = CONTENT_DESPITE_THE_STAR
            .iter()
            .any(|d| probe.starts_with(d));
        // Word writes the SAME note without the star — `{\footnote …}`, as
        // the specification does: without it, the note was read as ordinary
        // text, glued in the middle of the sentence that calls it
        // (`crème Note body here. end.`) and without a call.
        let is_note = keep_anyway
            || probe
                .strip_prefix("\\footnote")
                .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic()));
        if self.field_group(chars, &probe) {
            return;
        }
        if !keep_anyway && DESTINATIONS.iter().any(|d| probe.starts_with(d)) {
            self.skip_depth = depth;
        }
        // **A list item's marker is its `{\listtext …}` group**, and
        // LibreOffice writes the bullet as a Symbol-font private-use
        // glyph (`\u-3947`): read literally, an invisible character
        // and a tab. The group becomes a markdown marker instead — its
        // label when it carries one (`1.`, `a)`), `- ` otherwise — and
        // the item's `\ilvlN`, which comes AFTER the group, indents it.
        // `{\pntext …}` is the same group in the Word 6/95 spelling, still
        // written by WordPad and other generators: read literally it
        // served `·<tab>item` where `.docx`/`.odt` give `- item`.
        if self.note_depth == 0
            && (probe.starts_with("\\listtext") || probe.starts_with("\\pntext"))
        {
            self.skip_depth = depth;
            let label = listtext_label(chars.clone());
            // An EMPTY label is no list: LibreOffice gives every heading
            // an outline-numbering `{\listtext \tab}` with no number,
            // and a `- ` there turned each heading into a bullet.
            if !label.is_empty() {
                let marker = if label.chars().any(char::is_alphanumeric) {
                    format!("{label} ")
                } else {
                    "- ".to_string()
                };
                self.list_marker_at = Some(self.out.len());
                self.out.push_str(&marker);
            }
        }
        // A note nested in a note does not exist; the first
        // group met is the one that decides, and the next one does not
        // re-arm the class.
        if is_note && self.note_depth == 0 {
            self.note_depth = depth;
            self.note_kind = usize::from(probe.contains("\\ftnalt"));
            // The same call the Word and OpenDocument readers write
            // (`ooxml_note_calls`): numbered per class in order.
            let kind = self.note_kind;
            self.note_count[kind] += 1;
            let label = format!("[^{}{}]", ["", "e"][kind], self.note_count[kind]);
            let _ = write!(self.out, "{label}");
            let _ = write!(self.notes[kind], "{label}: ");
        }
    }

    /// **A hyperlink is a FIELD**: `{\field{\*\fldinst HYPERLINK
    /// "url"}{\fldrslt text}}`. The instruction sits in a `\*`
    /// group skipped by the caller, so the URL was lost and only `text`
    /// came out — where the `.docx` and `.odt` of the same source
    /// read `[text](url)`. The URL is read before the skip, and the
    /// result group is wrapped when it closes.
    /// In a note too: `See the source.` lost the address there
    /// that the `.odt` keeps (2026-10-04).
    ///
    /// True when the group is a result to skip whole (nothing else applies).
    fn field_group(&mut self, chars: &Chars, probe: &str) -> bool {
        if probe.starts_with("\\*\\fldinst") {
            self.pending_link = hyperlink_target(chars.clone());
            self.pending_copy =
                crate::docs::fields::is_a_copy_of_the_text(&field_instruction(chars.clone()));
        }
        if !probe.starts_with("\\fldrslt") {
            return false;
        }
        // The result of a table of contents copies the headings: skipped.
        if std::mem::take(&mut self.pending_copy) {
            self.skip_depth = self.depth;
            return true;
        }
        if let Some(url) = self.pending_link.take() {
            let in_note = self.note_depth > 0;
            let at = if in_note {
                self.notes[self.note_kind].len()
            } else {
                self.out.len()
            };
            self.link_open = Some((self.depth, at, url, in_note));
        }
        false
    }

    fn close_group(&mut self) {
        let depth = self.depth;
        if self.skip_depth > 0 && depth == self.skip_depth {
            self.skip_depth = 0;
        }
        if self.link_open.as_ref().is_some_and(|(d, ..)| *d == depth) {
            if let Some((_, at, url, in_note)) = self.link_open.take() {
                let buf = if in_note {
                    &mut self.notes[self.note_kind]
                } else {
                    &mut self.out
                };
                let text = buf.get(at..).unwrap_or("").trim().to_string();
                if !text.is_empty() {
                    buf.truncate(at);
                    let _ = write!(buf, "[{text}]({url})");
                }
            }
        }
        if self.note_depth > 0 && depth == self.note_depth {
            self.note_depth = 0;
            // Each note is a separate entry: without this bound, the
            // second would glue onto the first.
            self.notes[self.note_kind].push('\n');
        }
        if self.raised.is_some_and(|(d, _, _)| d == depth) {
            self.raised = None;
        }
        if self.unseen == Some(depth) {
            self.unseen = None;
        }
        // Floor at 0. An unbalanced `}` (truncated or damaged RTF) used
        // to push `depth` negative; a later destination then set
        // `skip_depth` to that negative value, which can never equal
        // the reset condition — the parser went permanently mute and
        // returned "" for the whole document. The opposite case is just
        // as bad: `depth` back at exactly 0 meant `skip_depth = 0` =
        // "not skipping", so `\info` (author, company, comments)
        // LEAKED into the agent's context.
        self.depth = (depth - 1).max(0);
    }

    /// After a `\`: escaped literal, hex byte, control symbol or control word.
    fn escape(&mut self, chars: &mut Chars) {
        match chars.peek().copied() {
            Some('\\') | Some('{') | Some('}') => {
                let lit = chars.next().unwrap();
                self.emit_shown(lit);
            }
            Some('\'') => {
                chars.next();
                let hex: String = (0..2).filter_map(|_| chars.next()).collect();
                if let Ok(b) = u8::from_str_radix(&hex, 16) {
                    self.emit_shown(b as char); // Latin-1 range
                }
            }
            // Control SYMBOLS, whose name is a single punctuation
            // character. The word scanner below only takes
            // alphanumerics, so it collected nothing and left the
            // punctuation to be emitted as text: `\~`, a non-breaking
            // space, came out as a literal `~` inside every quotation
            // the document had.
            // `\\*` marks « the following destination is ignorable ». It is
            // not text, and since `{\\*\\footnote …}` is no longer skipped
            // the asterisk landed IN the sentence: « carries the
            // argument.*\tNEEDLE-NOTE-FOOT ». A character the document does not
            // contain, fabricated by the neighbouring fix — same
            // class as the `~` the next arm exists to extinguish.
            Some('*') => {
                chars.next();
            }
            Some('~') => {
                chars.next();
                self.emit_shown(' ');
            }
            Some('_') => {
                chars.next();
                self.emit_shown('-');
            }
            _ => self.control_word(chars),
        }
    }

    fn control_word(&mut self, chars: &mut Chars) {
        let mut word = String::new();
        while let Some(&ch) = chars.peek() {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                word.push(ch);
                chars.next();
            } else {
                break;
            }
        }
        // One space after a control word is a delimiter.
        if chars.peek() == Some(&' ') {
            chars.next();
        }
        // `\uNNNN` — the ONLY way Word/LibreOffice encode a
        // character outside the codepage, i.e. every Cyrillic,
        // CJK, Greek and Hebrew document. Unhandled, the digits
        // were stripped as a numeric suffix and the ASCII
        // fallback that follows was emitted instead: "Привет"
        // came out as "??????" — a successful-looking
        // extraction of nothing.
        let is_unicode = word.starts_with('u')
            && word.len() > 1
            && word[1..].chars().all(|c| c.is_ascii_digit() || c == '-');
        if is_unicode {
            if let Ok(n) = word[1..].parse::<i32>() {
                // Negative values are the signed-16-bit form.
                let cp = if n < 0 { (n + 65536) as u32 } else { n as u32 };
                if let Some(ch) = char::from_u32(cp) {
                    self.emit_shown(ch);
                }
            }
            // Skip the fallback that follows, as many units as
            // the document's `\ucN` declares (1 by default, 0
            // meaning there is none to skip).
            for _ in 0..self.uc_count {
                if !skip_rtf_fallback_unit(chars) {
                    break;
                }
            }
        } else if word.starts_with("uc")
            && word.len() > 2
            && word[2..].chars().all(|c| c.is_ascii_digit())
        {
            // `\ucN` declares how many fallback units follow
            // each `\uN`. Word writes `\uc0` when it emits no
            // fallback at all, and skipping one there would eat
            // a REAL character.
            self.uc_count = word[2..].parse::<usize>().unwrap_or(1);
        } else if self.skip_depth == 0 {
            self.shown_control_word(&word, chars);
        }
    }

    /// A control word outside skipped groups, `\u`/`\uc` excepted.
    fn shown_control_word(&mut self, word: &str, chars: &mut Chars) {
        let w = word.trim_end_matches(|c: char| c.is_ascii_digit());
        let in_body = self.note_depth == 0 && !self.in_row;
        match w {
            // Inside a table row a paragraph break belongs
            // to the CELL: a newline there would cut the row.
            "par" | "line" if self.in_row => self.emit(' '),
            "par" | "line" | "sect" | "page" => {
                self.list_marker_at = None;
                self.emit('\n');
                self.para_start = Some(self.out.len());
            }
            // A heading declares its level in its paragraph
            // properties, before its text: `# ` is put at the
            // paragraph's start, like `\ilvl` indents a
            // marker after the fact. Ignored, the three
            // levels of a LibreOffice export read as prose.
            "outlinelevel" if in_body => {
                if let Some(at) = self.para_start.take() {
                    let level: usize = word[12..].parse().unwrap_or(0).min(5);
                    self.out
                        .insert_str(at, &format!("{} ", "#".repeat(level + 1)));
                }
            }
            // The paragraph's STYLE can be a heading too:
            // see `heading_styles`.
            "s" if in_body && word.len() > 1 => {
                let level = word[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(|n| self.heading_style.get(&n).copied());
                if let (Some(level), Some(at)) = (level, self.para_start) {
                    self.para_start = None;
                    self.out
                        .insert_str(at, &format!("{} ", "#".repeat(level.min(6))));
                }
            }
            "ilvl" => {
                let level: usize = word[4..].parse().unwrap_or(0).min(8);
                if let Some(at) = self.list_marker_at.take() {
                    self.out.insert_str(at, &"  ".repeat(level));
                }
            }
            "tab" => self.emit('\t'),
            "v" | "deleted" => {
                if word[w.len()..] == *"0" {
                    self.unseen = None;
                } else if self.unseen.is_none() {
                    self.unseen = Some(self.depth);
                }
            }
            "plain" => self.unseen = None,
            "super" => self.raised = Some((self.depth, '^', false)),
            "sub" => self.raised = Some((self.depth, '_', false)),
            "nosupersub" => self.raised = None,
            // A table: `\intbl` opens row content, `\cell`
            // ends a cell, `\row` ends the row. Ignored, the
            // cells were glued into words the document
            // never wrote (`ItemPriceWidget…`, 2026-10-03).
            "intbl" => self.in_row = true,
            "cell" => self.emit(CELL_END),
            "trowd" => self.cell_edges.clear(),
            "cellx" => self.cell_edges.push(word[5..].parse().unwrap_or(0)),
            "row" => {
                self.in_row = false;
                self.emit(ROW_EDGES);
                let edges = self
                    .cell_edges
                    .iter()
                    .map(i64::to_string)
                    .collect::<Vec<_>>()
                    .join(",");
                for ch in edges.chars() {
                    self.emit(ch);
                }
                self.emit('\n');
            }
            // A table INSIDE a cell (`\nestcell`, `\nestrow`)
            // reads inside that cell: taken as `\cell`/`\row`
            // its cells widened the outer row and its row
            // closed it (`| Outer A2 | In1 | In2 | In3 | In4 |`,
            // 2026-10-04) — the `.doc` and the `.docx` of the
            // same file keep `In1 In2 In3 In4` in the cell.
            "nestcell" | "nestrow" => self.emit(' '),
            // `\binN` is followed by N RAW bytes of an
            // embedded object; without consuming them their
            // printable content lands in the text.
            "bin" => {
                let n: usize = word[3..].parse().unwrap_or(0);
                for _ in 0..n {
                    if chars.next().is_none() {
                        break;
                    }
                }
            }
            _ => {}
        }
    }

    fn text(&mut self, c: char) {
        if self.skip_depth != 0 {
            return;
        }
        if let Some((_, mark, decided @ false)) = self.raised.as_mut() {
            if !c.is_whitespace() {
                *decided = true;
                if !c.is_alphabetic() {
                    let mark = *mark;
                    self.emit(mark);
                }
            }
        }
        self.emit(c);
    }

    pub(super) fn finish(self) -> String {
        let mut out = self.out;
        // The notes at the end of the text, under the same headings as the other two
        // format families — the same source converted must read the same.
        for (label, text) in crate::docs::NOTE_SECTIONS.iter().zip(&self.notes) {
            if text.trim().is_empty() {
                continue;
            }
            let _ = write!(out, "\n\n## {label}\n{}\n", text.trim());
        }
        let out = rows_as_tables(&out);
        // Collapse the blank-line runs the control words leave behind.
        let mut cleaned = String::with_capacity(out.len());
        let mut blanks = 0;
        for line in out.lines() {
            if line.trim().is_empty() {
                blanks += 1;
                if blanks > 1 {
                    continue;
                }
            } else {
                blanks = 0;
            }
            cleaned.push_str(line.trim_end());
            cleaned.push('\n');
        }
        cleaned.trim().to_string()
    }
}
