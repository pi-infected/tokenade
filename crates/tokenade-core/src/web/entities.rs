//! What is left once the markup is gone: tags dropped, entities decoded.
//!
//! The last lexical pass of the converter, and the only place that knows the
//! HTML entity table.

use super::*;

/// Remove every remaining HTML tag (`<…>`), tolerating `>` inside quoted
/// attribute values (see [`TAG_ATTRS`]).
pub(super) fn strip_all_tags(s: &str) -> String {
    re(&format!(r"(?s)<[a-zA-Z/!?]{TAG_ATTRS}>"))
        .replace_all(s, "")
        .into_owned()
}

/// Decode the HTML entities a content extractor cares about.
///
/// The set used to stop at punctuation, on the reasoning that anything else was
/// "rare enough" to leave raw. That reasoning was wrong in a way that only
/// shows on non-English pages: `&auml;` is not exotic, it is every German page,
/// and `&eacute;` every French one. A German search result reached the agent as
/// `Welche Dezibelwerte sind f&uuml;r ein Klimager&auml;t im Schlafzimmer` —
/// readable, but wrong, and wrong in the delivered text.
///
/// So the LETTER entities are complete (all of Latin-1, both cases) while the
/// symbol set stays curated. Still no 1 MB table: anything past this is genuinely
/// rare, and a raw `&xyz;` beats a dependency.
pub fn decode_entities(s: &str) -> String {
    let pairs: &[(&str, &str)] = &[
        ("&nbsp;", " "),
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&mdash;", "—"),
        ("&ndash;", "–"),
        ("&hellip;", "…"),
        ("&laquo;", "«"),
        ("&raquo;", "»"),
        ("&copy;", "©"),
        // Doc-generator headerlink artifact (`<a>&para;</a>` after every
        // heading) — decoding to empty drops the noise.
        ("&para;", ""),
        ("&sect;", "§"),
        ("&middot;", "·"),
        ("&bull;", "•"),
        ("&reg;", "®"),
        ("&trade;", "™"),
        ("&aacute;", "á"),
        ("&agrave;", "à"),
        ("&acirc;", "â"),
        ("&auml;", "ä"),
        ("&atilde;", "ã"),
        ("&aring;", "å"),
        ("&eacute;", "é"),
        ("&egrave;", "è"),
        ("&ecirc;", "ê"),
        ("&euml;", "ë"),
        ("&iacute;", "í"),
        ("&igrave;", "ì"),
        ("&icirc;", "î"),
        ("&iuml;", "ï"),
        ("&itilde;", "ĩ"),
        ("&oacute;", "ó"),
        ("&ograve;", "ò"),
        ("&ocirc;", "ô"),
        ("&ouml;", "ö"),
        ("&otilde;", "õ"),
        ("&uacute;", "ú"),
        ("&ugrave;", "ù"),
        ("&ucirc;", "û"),
        ("&uuml;", "ü"),
        ("&utilde;", "ũ"),
        ("&uring;", "ů"),
        ("&yacute;", "ý"),
        ("&ycirc;", "ŷ"),
        ("&yuml;", "ÿ"),
        ("&Aacute;", "Á"),
        ("&Agrave;", "À"),
        ("&Acirc;", "Â"),
        ("&Auml;", "Ä"),
        ("&Atilde;", "Ã"),
        ("&Aring;", "Å"),
        ("&Eacute;", "É"),
        ("&Egrave;", "È"),
        ("&Ecirc;", "Ê"),
        ("&Euml;", "Ë"),
        ("&Iacute;", "Í"),
        ("&Igrave;", "Ì"),
        ("&Icirc;", "Î"),
        ("&Iuml;", "Ï"),
        ("&Itilde;", "Ĩ"),
        ("&Oacute;", "Ó"),
        ("&Ograve;", "Ò"),
        ("&Ocirc;", "Ô"),
        ("&Ouml;", "Ö"),
        ("&Otilde;", "Õ"),
        ("&Uacute;", "Ú"),
        ("&Ugrave;", "Ù"),
        ("&Ucirc;", "Û"),
        ("&Uuml;", "Ü"),
        ("&Utilde;", "Ũ"),
        ("&Uring;", "Ů"),
        ("&Yacute;", "Ý"),
        ("&Ycirc;", "Ŷ"),
        ("&Yuml;", "Ÿ"),
        ("&ccedil;", "ç"),
        ("&Ccedil;", "Ç"),
        ("&ntilde;", "ñ"),
        ("&Ntilde;", "Ñ"),
        ("&szlig;", "ß"),
        ("&aelig;", "æ"),
        ("&AElig;", "Æ"),
        ("&oslash;", "ø"),
        ("&Oslash;", "Ø"),
        ("&eth;", "ð"),
        ("&ETH;", "Ð"),
        ("&thorn;", "þ"),
        ("&THORN;", "Þ"),
        ("&iexcl;", "¡"),
        ("&iquest;", "¿"),
        ("&deg;", "°"),
        ("&plusmn;", "±"),
        ("&frac12;", "½"),
        ("&frac14;", "¼"),
        ("&frac34;", "¾"),
        ("&times;", "×"),
        ("&divide;", "÷"),
        ("&euro;", "€"),
        ("&pound;", "£"),
        ("&yen;", "¥"),
        ("&cent;", "¢"),
        ("&dagger;", "†"),
        ("&permil;", "‰"),
        ("&lsaquo;", "‹"),
        ("&rsaquo;", "›"),
        ("&sbquo;", "‚"),
        ("&bdquo;", "„"),
        ("&circ;", "ˆ"),
        ("&tilde;", "˜"),
        ("&minus;", "−"),
    ];
    // ONE pass over every reference, each decoded once. Replacing the table
    // entry by entry decoded `&amp;` first and then read its output again:
    // `&amp;lt;` (a page that SHOWS `&lt;`, every HTML tutorial) reached the
    // agent as `<`, and `&amp;#60;` the same. A reference the table does not
    // know, or a code point that does not exist, stays verbatim rather than
    // vanish.
    re(r"&(#[xX][0-9A-Fa-f]{1,6}|#[0-9]{1,7}|[A-Za-z][A-Za-z0-9]{1,31});")
        .replace_all(s, |c: &regex::Captures<'_>| {
            let whole = &c[0];
            let name = &c[1];
            let numeric = match name.strip_prefix('#') {
                Some(n) => match n.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok(),
                    None => n.parse::<u32>().ok(),
                },
                None => None,
            };
            if name.starts_with('#') {
                return numeric
                    .and_then(char::from_u32)
                    .map_or_else(|| whole.to_string(), |ch| ch.to_string());
            }
            pairs
                .iter()
                .find(|(from, _)| *from == whole)
                .map_or_else(|| whole.to_string(), |(_, to)| (*to).to_string())
        })
        .into_owned()
}

#[cfg(test)]
mod one_pass {
    use super::decode_entities;

    /// Each reference is decoded once: what `&amp;` produces is never read
    /// again, and what cannot be decoded is kept rather than dropped.
    #[test]
    fn an_escaped_reference_stays_a_reference() {
        assert_eq!(
            decode_entities("type &amp;lt;br&amp;gt;"),
            "type &lt;br&gt;"
        );
        assert_eq!(decode_entities("&amp;#60;"), "&#60;");
        assert_eq!(
            decode_entities("f&uuml;r &lt;b&gt; &#228; &#xE9;"),
            "für <b> ä é"
        );
        assert_eq!(
            decode_entities("&#xD800; &bogus; &#39;"),
            "&#xD800; &bogus; '"
        );
        assert_eq!(decode_entities("AT&T; R&D"), "AT&T; R&D");
    }
}
