//! `cp` — copy files. Output is usually empty on success, with error
//! messages on failure (locale-dependent text). Passthrough.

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
    fn rejects_empty_passes_through_otherwise() {
        assert!(!detect(""));
        assert_eq!(compact("cp: /x: No such file\n"), "cp: /x: No such file");
    }
}
