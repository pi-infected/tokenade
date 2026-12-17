//! `ruby_runtime` — Ruby runtime traceback.
//!
//! Archetype: strip

pub fn detect(text: &str) -> bool {
    text.contains("from (irb):") || text.contains("(irb):") || text.contains(" from /") || text.contains("in `")
}

pub fn compact(text: &str) -> String {
    crate::archetypes::strip_noise(text, &["	from /usr/lib/ruby", "	from /usr/share/rubygems"], "ruby system frames")
}

crate::archetypes::detect_gated_entry_points!();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detector_rejects_empty() {
        assert!(!detect(""));
        assert!(!detect("   \n"));
    }

    #[test]
    fn try_compact_some_or_none() {
        let s = "sample output line\nsecond line\n";
        let _ = try_compact(s);
        let _ = compact(s);
        let _ = compact_with_savings(s);
    }
}
