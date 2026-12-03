//! # Aero Built-in PDF Viewer & Print-to-PDF (`no_std + alloc`)
//!
//! Pure-Rust PDF parser/viewer (`%PDF-` -> HTML reader view) and `%PDF-1.4` writer.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, format, string::String, vec::Vec};

/// Returns `true` if `data` starts with `%PDF-`.
pub fn is_pdf_bytes(data: &[u8]) -> bool {
    data.windows(5).take(64).any(|w| w == b"%PDF-")
}

/// Extracts literal text runs from PDF `(...) Tj` and `[...] TJ` operators and builds a clean viewer HTML page.
pub fn parse_pdf_to_html(data: &[u8], title_hint: &str) -> String {
    let text = String::from_utf8_lossy(data);
    let mut extracted = Vec::new();
    let mut i = 0usize;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'(' {
            let mut s = String::new();
            i += 1;
            let mut esc = false;
            while i < bytes.len() {
                let b = bytes[i];
                if esc {
                    s.push(b as char);
                    esc = false;
                } else if b == b'\\' {
                    esc = true;
                } else if b == b')' {
                    break;
                } else if (0x20..=0x7E).contains(&b) {
                    s.push(b as char);
                }
                i += 1;
            }
            let trimmed = s.trim();
            if !trimmed.is_empty() && !trimmed.starts_with("PDF-") {
                extracted.push(trimmed.to_owned());
            }
        }
        i += 1;
    }

    let page_count = text
        .matches("/Type /Page")
        .count()
        .saturating_sub(text.matches("/Type /Pages").count())
        .max(1);
    let safe_title = title_hint.replace('<', "&lt;").replace('>', "&gt;");
    let mut body = String::new();
    if extracted.is_empty() {
        body.push_str("<p>PDF Document loaded (binary/compressed streams).</p>");
    } else {
        for line in &extracted {
            let esc = line
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            body.push_str(&format!("<p>{esc}</p>"));
        }
    }

    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{safe_title} (PDF)</title>\
         <style>body{{margin:0;background:#1e293b;color:#e2e8f0;font-family:sans-serif;padding:24px}}\
         .toolbar{{max-width:780px;margin:0 auto 16px;background:#0f172a;padding:12px 18px;border-radius:8px;display:flex;justify-content:space-between}}\
         .page{{max-width:780px;margin:0 auto;background:#ffffff;color:#0f172a;padding:40px;border-radius:8px;box-shadow:0 8px 24px rgba(0,0,0,0.4)}}\
         </style></head><body>\
         <div class=\"toolbar\"><span><strong>Aero PDF Viewer</strong> — {safe_title}</span><span>{page_count} page(s)</span></div>\
         <div class=\"page\">{body}</div></body></html>"
    )
}

/// Generates a valid `%PDF-1.4` document from `title` and `lines` (for Print / `Page.printToPDF`).
pub fn generate_pdf_from_text(title: &str, lines: &[&str]) -> Vec<u8> {
    let mut stream = String::from("BT\n/F1 14 Tf\n50 760 Td\n");
    let esc_title = title.replace('(', "\\(").replace(')', "\\)");
    stream.push_str(&format!("({esc_title}) Tj\n0 -24 Td\n/F1 11 Tf\n"));
    for line in lines.iter().take(45) {
        let esc = line
            .replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)");
        stream.push_str(&format!("({esc}) Tj\n0 -16 Td\n"));
    }
    stream.push_str("ET\n");

    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = Vec::new();

    let objs = [
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_owned(),
        "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_owned(),
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n".to_owned(),
        format!(
            "4 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            stream.len(),
            stream
        ),
        "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_owned(),
    ];

    for obj in &objs {
        offsets.push(out.len());
        out.extend_from_slice(obj.as_bytes());
    }

    let xref_pos = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    out
}
