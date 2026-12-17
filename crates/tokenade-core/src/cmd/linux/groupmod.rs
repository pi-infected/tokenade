//! `groupmod` — Modify group — silent on success.
//!
//! Archetype: passthrough

pub fn detect(_text: &str) -> bool {
    false
}

pub fn compact(text: &str) -> String {
    crate::archetypes::passthrough(text)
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
