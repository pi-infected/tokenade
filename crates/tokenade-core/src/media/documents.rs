//! **A document's text**, with a scanned PDF's pages read by OCR when the
//! machine can: the one entry the Read and WebFetch hooks and the compactors
//! share.

use super::*;

/// A document's text, as `docs::extract` reads it, with a scanned PDF's pages
/// read by OCR when the machine can (see `scanned`).
pub fn extract_document(bytes: &[u8], fmt: crate::docs::Format) -> String {
    let text = crate::docs::extract(bytes, fmt);
    if fmt == crate::docs::Format::Pdf {
        ocr_scanned_pdf_pages(&text, bytes)
    } else {
        text
    }
}

/// [`extract_document`], with the savings of the text actually served.
pub fn extract_document_with_savings(
    bytes: &[u8],
    fmt: crate::docs::Format,
) -> (String, crate::Savings) {
    let (text, savings) = crate::docs::extract_with_savings(bytes, fmt);
    if fmt != crate::docs::Format::Pdf || scanned::scanned_pages(&text).is_empty() {
        return (text, savings);
    }
    let text = ocr_scanned_pdf_pages(&text, bytes);
    let after = crate::tokenizer::estimate(&text);
    (text, crate::Savings::new(savings.tokens_before, after))
}
