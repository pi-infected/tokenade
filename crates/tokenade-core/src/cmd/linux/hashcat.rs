//! `hashcat` — Hashcat.
//!
//! Archetype: strip

pub fn detect(text: &str) -> bool {
    text.contains("Session..........:") || text.contains("Status...........:")
}

pub fn compact(text: &str) -> String {
    crate::archetypes::strip_noise(text, &["[s]tatus [p]ause", "    "], "hashcat status")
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
