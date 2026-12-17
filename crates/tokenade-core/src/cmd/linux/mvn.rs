//! `mvn` — Maven build output.
//!
//! Archetype: strip

pub fn detect(text: &str) -> bool {
    text.contains("[INFO]") || text.contains("[WARNING]") || text.contains("[ERROR]") || text.contains("BUILD SUCCESS") || text.contains("BUILD FAILURE")
}

pub fn compact(text: &str) -> String {
    crate::archetypes::strip_noise(text, &["[INFO] -----------", "[INFO] Downloading from", "[INFO] Downloaded from"], "maven info banners")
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
