//! `python_runtime` — Python runtime traceback. Drops stdlib frames (frozen importlib, /usr/lib/python).
//!
//! Archetype: strip

pub fn detect(text: &str) -> bool {
    text.contains("Traceback (most recent call last):") || text.contains("File \"") || text.contains("  File \"")
}

pub fn compact(text: &str) -> String {
    crate::archetypes::strip_noise(text, &["  File \"<frozen importlib", "  File \"/usr/lib/python"], "stdlib frames")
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
