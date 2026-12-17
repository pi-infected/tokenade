//! `kubectl_kustomize` — kubectl kustomize.
//!
//! Archetype: strip

pub fn detect(text: &str) -> bool {
    text.lines().any(|l| l.trim_start().starts_with("apiVersion:") || l.trim_start().starts_with("kind:") || l.trim_start().starts_with("name:"))
}

pub fn compact(text: &str) -> String {
    crate::archetypes::strip_noise(text, &["---"], "yaml sep")
}

crate::archetypes::detect_gated_entry_points!();

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn detector_rejects_empty() { assert!(!detect("")); }
    #[test] fn try_compact_some_or_none() {
        let _ = try_compact("sample\n");
        let _ = compact("sample\n");
        let _ = compact_with_savings("sample\n");
    }
}
