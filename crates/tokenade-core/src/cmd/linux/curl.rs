//! `curl` — curl -v — drops verbose TLS / connection setup but keeps headers (> and <).
//!
//! Archetype: strip

pub fn detect(text: &str) -> bool {
    text.contains("* Connected to") || text.contains("> ") || text.contains("< ") || text.contains("* Trying")
}

pub fn compact(text: &str) -> String {
    crate::archetypes::strip_noise(text, &["* Closing connection", "* Connection #", "* SSL connection using", "* Server certificate:", "*   subject:", "*   issuer:", "*   start date:", "*   expire date:", "*   subjectAltName:", "*   common name:", "* TLSv1", "* ALPN"], "curl tls/conn debug")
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
