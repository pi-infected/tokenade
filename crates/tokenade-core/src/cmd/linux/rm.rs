//! `rm` — remove files. Silent on success; locale-dependent error
//! text on failure. Passthrough preserves the locale message verbatim
//! (e.g. `rm: /nonexistent: Datei oder Verzeichnis nicht gefunden`).

pub fn detect(text: &str) -> bool {
    crate::archetypes::any_output(text)
}

pub fn compact(text: &str) -> String {
    crate::archetypes::passthrough(text)
}

crate::archetypes::detect_gated_entry_points!();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty() {
        assert!(!detect(""));
    }

    #[test]
    fn preserves_locale_message() {
        // German locale variant should round-trip without UTF-8 mangling.
        let de = "rm: /x: Datei oder Verzeichnis nicht gefunden";
        assert_eq!(compact(de), de);
    }
}
