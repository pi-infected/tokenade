//! `gzip` — gzip output — drops noisy gzip: lines, keeps ratio summary.
//!
//! Archetype: strip

pub fn detect(text: &str) -> bool {
    text.contains("gzip:")
}

pub fn compact(text: &str) -> String {
    crate::archetypes::strip_noise(text, &["gzip: input", "gzip: warning"], "gzip noise")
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
