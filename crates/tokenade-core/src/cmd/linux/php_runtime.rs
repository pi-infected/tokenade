//! `php_runtime` — PHP runtime errors.
//!
//! Archetype: strip

pub fn detect(text: &str) -> bool {
    text.contains("PHP Fatal error") || text.contains("PHP Warning:") || text.contains("PHP Notice:") || text.contains("PHP Parse error")
}

pub fn compact(text: &str) -> String {
    crate::archetypes::strip_noise(text, &["PHP Stack trace", "PHP   "], "php trace lines")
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
