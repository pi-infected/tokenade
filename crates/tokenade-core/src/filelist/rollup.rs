//! The listing's lines read per shape, and the directory/extension rollup
//! rendered from them.

use std::collections::BTreeMap;
use std::fmt::Write;

use super::detect::{listing_line_is_path, Shape};
use super::{
    common_path_segments, normalise_path, split_top_and_ext_below, EXTENSIONS_CAP,
    MIN_FILES_TO_FOLD, TOP_DIRS_CAP,
};

/// Fewer than [`MIN_FILES_TO_FOLD`] path-shaped entries in `text`.
pub(super) fn too_few_files(text: &str, shape: Shape) -> bool {
    let mut quick_count = 0usize;
    for raw in text.lines() {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let counts_as_file = match shape {
            Shape::Find => listing_line_is_path(t),
            Shape::Tree => t.contains("── "),
            Shape::LsLaR => t.starts_with("-rw") || t.starts_with("-r-"),
        };
        if counts_as_file {
            quick_count += 1;
            if quick_count >= MIN_FILES_TO_FOLD {
                break;
            }
        }
    }
    quick_count < MIN_FILES_TO_FOLD
}

/// The listing's lines, sorted into file entries and foreign lines.
#[derive(Default)]
pub(super) struct Listing<'a> {
    pub(super) unmatched: Vec<String>,
    // Collected first, grouped second. The grouping key is the first path
    // segment BELOW the root every entry shares, and that root is not known
    // until the last line is read.
    pub(super) paths: Vec<&'a str>,
    // The paths as WRITTEN, for the rendering that lists them: `normalise_path`
    // strips the leading `/`, fine for counting, wrong for shipping.
    pub(super) written: Vec<&'a str>,
    // `normalise_path` drops the leading `/`, so the shared root would be
    // rendered as a relative path it is not. Remembered here, restored in
    // the header only.
    pub(super) rooted_at_slash: bool,
}

impl<'a> Listing<'a> {
    pub(super) fn parse(text: &'a str, shape: Shape) -> Self {
        let mut l = Listing::default();
        for raw in text.lines() {
            let line = raw.trim_end();
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let path = match shape {
                Shape::Find => l.find_line(line, trimmed),
                Shape::Tree => l.tree_line(line, trimmed),
                Shape::LsLaR => l.ls_line(line, trimmed),
            };
            if let Some(path) = path.filter(|p| !p.is_empty()) {
                l.paths.push(path);
            }
        }
        l
    }

    fn find_line(&mut self, line: &str, trimmed: &'a str) -> Option<&'a str> {
        if listing_line_is_path(trimmed) {
            self.rooted_at_slash |= trimmed.starts_with('/');
            self.written.push(trimmed);
            Some(normalise_path(trimmed))
        } else {
            // `find: '…': Permission denied` and other non-path
            // lines — keep them instead of silently dropping.
            self.unmatched.push(line.to_string());
            None
        }
    }

    fn tree_line(&mut self, line: &str, trimmed: &'a str) -> Option<&'a str> {
        // Tree lines have a leading prefix of `│ `, `├── `, `└── `.
        // The file/dir name comes after the last `── `.
        if let Some((_, name)) = trimmed.rsplit_once("── ") {
            // Ignore directories (commonly end with `/` in tree -F mode,
            // or no extension at all). To be safe, count everything as
            // a file when it has an extension; otherwise skip.
            let n = name.trim_end_matches('/');
            return (!n.is_empty() && n.contains('.')).then_some(n);
        }
        // No tree prefix at all → not tree output (a mixed doc);
        // structure-only lines (bare dir names, `N directories`)
        // are tree noise. Keep the foreign lines.
        if !trimmed.contains("── ")
            && !trimmed.starts_with('│')
            && !trimmed.ends_with(" directories")
            && !trimmed.ends_with(" files")
            && trimmed.split_whitespace().count() > 1
        {
            self.unmatched.push(line.to_string());
        }
        None
    }

    fn ls_line(&mut self, line: &str, trimmed: &'a str) -> Option<&'a str> {
        // ls -laR lines: `-rw-r--r-- 1 user user 123 Jan 15 10:00 name`.
        // Parse by splitting whitespace; basename is the LAST field.
        // Skip directory-header lines (`./foo:`) and `total N` lines.
        if trimmed.starts_with('-') && (trimmed.starts_with("-rw") || trimmed.starts_with("-r-")) {
            return trimmed.split_whitespace().last();
        }
        let is_ls_noise = trimmed.ends_with(':')
            || trimmed.starts_with("total ")
            || trimmed.starts_with('d')
            // A symlink row (`lrwxrwxrwx …`), not `ls: cannot open …`: the
            // error is the one line the agent must still see.
            || (trimmed.starts_with('l') && !trimmed.starts_with("ls:"))
            || trimmed.is_empty();
        if !is_ls_noise {
            self.unmatched.push(line.to_string());
        }
        None
    }
}

/// Files per top-level directory (below the shared root), per extension,
/// and per extension inside each directory.
#[derive(Default)]
struct Counts {
    by_dir: BTreeMap<String, usize>,
    by_dir_ext: BTreeMap<String, BTreeMap<String, usize>>,
    by_ext: BTreeMap<String, usize>,
}

impl Counts {
    fn of(paths: &[&str], skip: usize) -> Self {
        let mut c = Counts::default();
        for path in paths {
            let (top, ext) = split_top_and_ext_below(path, skip);
            *c.by_dir.entry(top.clone()).or_insert(0) += 1;
            if let Some(e) = ext {
                *c.by_ext.entry(e.clone()).or_insert(0) += 1;
                *c.by_dir_ext.entry(top).or_default().entry(e).or_insert(0) += 1;
            }
        }
        c
    }
}

/// The rollup: summary, shared root, per-directory and per-extension
/// breakdowns, then the foreign lines. `None` when no line parsed as a file.
pub(super) fn census(shape: Shape, listing: &Listing) -> Option<String> {
    let paths = &listing.paths;
    let total_files = paths.len();
    // The shared root, and why grouping without it says nothing.
    //
    // `split_top_and_ext` keys on the FIRST segment. For `find .` that is
    // real (`crates`, `docs`, `tests`). For `find /abs/path` — the form this
    // repo's own instructions ask for — it is the first segment of an
    // absolute path, so every entry lands in one group called `home` and the
    // breakdown reports "1 top-level directory" for a listing spanning 88 of
    // them. Measured on a real 400-path listing: 88 directories, one group.
    //
    // UNCAPPED, and that was measured rather than assumed. Capping at
    // `segments - 1` of the shortest entry looks right — a set of files does
    // not share a directory through its filenames — but `find /one/deep`
    // lists its own root as the first line, and that line then drags the
    // whole grouping one level shallower: `src` and `docs` collapse back
    // into a single group `deep`. The cases the cap was written for cost
    // nothing without it: a path consumed entirely leaves no segment below
    // the root, which `split_top_and_ext_below` already renders `(root)` —
    // exactly what the capped form produced for them.
    let skip = common_path_segments(paths);
    let shared_root = if skip == 0 {
        String::new()
    } else {
        paths[0].split('/').take(skip).collect::<Vec<_>>().join("/")
    };
    let counts = Counts::of(paths, skip);

    if total_files == 0 {
        return None;
    }

    let mut out = String::with_capacity(2048);
    let shape_label = match shape {
        Shape::Find => "find",
        Shape::Tree => "tree",
        Shape::LsLaR => "ls -laR",
    };
    let n_dirs = counts.by_dir.len();
    // Top summary — restored after the L122 banner-strip pass.
    let _ = writeln!(
        out,
        "{shape_label}, {total_files} file(s) across {n_dirs} director{} \
         — a rollup: no individual path is listed below. Narrow the command \
         (a subdirectory, or a `-name` or glob filter) to see them.",
        if n_dirs == 1 { "y" } else { "ies" }
    );
    // On its OWN line, never inside the sentence. The redaction pass runs
    // after this function and scrubs a path under `$HOME` to nothing, which
    // mid-sentence reads as `400 file(s) under  across 3 directories`.
    if !shared_root.is_empty() {
        let _ = writeln!(
            out,
            "shared root: {}{shared_root}/",
            if listing.rooted_at_slash { "/" } else { "" }
        );
    }
    write_dir_breakdown(&mut out, &counts);
    write_ext_breakdown(&mut out, &counts.by_ext, total_files);
    if !listing.unmatched.is_empty() {
        out.push('\n');
        out.push_str(&crate::auto::compact_remainder(
            &listing.unmatched.join("\n"),
        ));
    }
    Some(out.trim_end().to_string())
}

/// Per top-level directory breakdown, sorted by file count desc.
fn write_dir_breakdown(out: &mut String, counts: &Counts) {
    let mut dirs_sorted: Vec<_> = counts.by_dir.iter().collect();
    dirs_sorted.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));

    out.push_str("\nbreakdown by directory:\n");
    for (dir, count) in dirs_sorted.iter().take(TOP_DIRS_CAP) {
        // Per-dir extension top-5.
        let ext_summary = counts
            .by_dir_ext
            .get(*dir)
            .map(top5_exts)
            .unwrap_or_default();
        let _ = writeln!(out, "  {:<32} {} file(s){}", dir, count, ext_summary);
    }
    if dirs_sorted.len() > TOP_DIRS_CAP {
        let _ = writeln!(
            out,
            "  … {} more directories elided",
            dirs_sorted.len() - TOP_DIRS_CAP
        );
    }
}

fn top5_exts(exts: &BTreeMap<String, usize>) -> String {
    let mut v: Vec<_> = exts.iter().collect();
    if v.is_empty() {
        return String::new();
    }
    v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let top5: Vec<_> = v.iter().take(5).map(|(e, c)| format!("{e}: {c}")).collect();
    format!("  ({})", top5.join(", "))
}

/// Global extension breakdown.
fn write_ext_breakdown(out: &mut String, by_ext: &BTreeMap<String, usize>, total_files: usize) {
    let mut ext_sorted: Vec<_> = by_ext.iter().collect();
    ext_sorted.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));

    let _ = write!(out, "\nby extension ({} distinct):\n", ext_sorted.len());
    for (ext, count) in ext_sorted.iter().take(EXTENSIONS_CAP) {
        let pct = (**count as f64 * 100.0) / (total_files as f64);
        let _ = writeln!(out, "  {ext:<10} {count:>6}  ({pct:>5.1}%)");
    }
    if ext_sorted.len() > EXTENSIONS_CAP {
        let _ = writeln!(
            out,
            "  … {} more extension(s) elided",
            ext_sorted.len() - EXTENSIONS_CAP
        );
    }
}
