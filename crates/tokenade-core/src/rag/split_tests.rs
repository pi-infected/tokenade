// The tests of `rag::split`.
//
// Spliced by `include!` from `split.rs`: the same module, so the same
// private access and the same `super::` paths.

#[cfg(test)]
mod unit_cutting {
    use super::*;

    fn lines(s: &[&str]) -> Vec<String> {
        s.iter().map(|l| l.to_string()).collect()
    }

    /// A fence right after prose — no blank between — still opens its own
    /// unit: the prose is flushed first, the fenced block kept whole.
    #[test]
    fn a_fence_after_prose_opens_its_own_unit() {
        let units = UnitCut::units_of(&lines(&["Some prose line.", "```", "code()", "```"]));
        assert_eq!(
            units,
            vec![lines(&["Some prose line."]), lines(&["```", "code()", "```"])]
        );
    }

    /// In a short unit, only the fat line is cut into sentences; a line that
    /// fits passes through as it is.
    #[test]
    fn only_the_fat_line_of_a_short_unit_is_cut() {
        let max = 60;
        let fat = "This sentence is long enough to count. ".repeat(6);
        let out = chop_oversized(lines(&[fat.trim_end(), "short tail"]), true, max);
        assert!(out.len() > 1, "{out:?}");
        assert!(out.iter().all(|(c, _)| c.iter().map(|l| l.chars().count() + 1).sum::<usize>() <= max));
        assert!(out.iter().any(|(c, _)| c.iter().any(|l| l == "short tail")), "{out:?}");
        // Only the first chunk keeps the blank that preceded the unit.
        assert!(out[0].1 && out[1..].iter().all(|(_, b)| !b));
    }

    /// Three lines that each fit, though together they are over the budget,
    /// give the line chopper nothing new: the unit goes out whole.
    #[test]
    fn a_short_unit_of_lines_that_each_fit_goes_out_whole() {
        let max = 40;
        let line = "w".repeat(max);
        let u = lines(&[&line, &line, &line]);
        assert_eq!(chop_oversized(u.clone(), true, max), vec![(u, true)]);
    }

    /// Nothing in, nothing out: no empty chunk, no empty block.
    #[test]
    fn an_empty_input_makes_no_chunk_and_no_block() {
        assert!(chop_lines(Vec::new(), 100).is_empty());
        assert!(accumulate(Vec::new(), 10, 100).is_empty());
    }
}
