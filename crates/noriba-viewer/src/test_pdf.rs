//! Tiny PDF files for tests (v0.5.8). Hand-assembled objects with a
//! correct xref table; no compression, no images. Not part of the product.

#![doc(hidden)]

/// Assemble `objects` (object i+1 is `objects[i]`; object 1 must be the
/// catalog) into a PDF 1.4 file.
pub fn assemble(objects: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body.as_bytes());
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn stream(body: &str) -> String {
    format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len())
}

/// `pages` pages of Helvetica text: a heading `Page N` and 10 lines
/// `pN line i: The quick brown fox jumps over the lazy dog`.
pub fn simple_text(pages: u32) -> Vec<u8> {
    simple_text_sized(pages, 792)
}

/// `simple_text` on 612 x `height` pt pages (the text keeps its distance
/// from the bottom edge): a reload into other page heights moves every
/// page's offset, so only a real position restore lands on the same page.
pub fn simple_text_sized(pages: u32, height: u32) -> Vec<u8> {
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        String::new(), // pages, filled below
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut kids = Vec::new();
    for p in 1..=pages {
        let mut content = format!("BT /F1 24 Tf 72 720 Td (Page {p}) Tj ET\n");
        for i in 1..=10 {
            let y = 680 - i * 18;
            content.push_str(&format!(
                "BT /F1 11 Tf 72 {y} Td (p{p} line {i}: The quick brown fox jumps over the lazy dog) Tj ET\n"
            ));
        }
        objs.push(stream(&content));
        let content_id = objs.len();
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 {height}] /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
        ));
        kids.push(format!("{} 0 R", objs.len()));
    }
    objs[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {pages} >>",
        kids.join(" ")
    );
    assemble(&objs)
}

/// Two pages; page 1 carries a Text (sticky note) by `agent-claude` and a
/// Highlight by `agent-codex`, page 2 a second Text. No appearance streams.
pub fn annotated() -> Vec<u8> {
    let page1 = "BT /F1 18 Tf 72 720 Td (Annotated page one) Tj ET\nBT /F1 12 Tf 72 690 Td (This sentence is highlighted by the agent.) Tj ET\n";
    let page2 = "BT /F1 18 Tf 72 720 Td (Page two has one note.) Tj ET\n";
    let objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [4 0 R 7 0 R] /Count 2 >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 5 0 R /Annots [6 0 R 9 0 R] >>".to_string(),
        stream(page1),
        "<< /Type /Annot /Subtype /Text /Rect [300 740 320 760] /Contents (Sticky note: please rewrite the intro.) /T (agent-claude) /Name /Note /Open false /F 4 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 8 0 R /Annots [10 0 R] >>".to_string(),
        stream(page2),
        "<< /Type /Annot /Subtype /Highlight /Rect [72 684 400 702] /QuadPoints [72 702 400 702 72 684 400 684] /C [1 1 0] /Contents (Highlight comment: cite the source here.) /T (agent-codex) /F 4 >>".to_string(),
        "<< /Type /Annot /Subtype /Text /Rect [72 700 92 720] /Contents (Second page note.) /T (agent-claude) /Name /Note /Open false /F 4 >>".to_string(),
    ];
    assemble(&objs)
}

/// The object ids (`<n>R`) of `edge_annotations`' three Text notes.
pub const EDGE_RIGHT_ID: &str = "6R";
pub const EDGE_BOTTOM_ID: &str = "7R";
pub const EDGE_LONG_ID: &str = "8R";

/// One 612 x 792 pt page with three Text (sticky note) annotations by
/// `agent-edge`, no appearance streams: `EDGE_RIGHT_ID` touches the right
/// edge, `EDGE_BOTTOM_ID` the bottom edge (pdf.js would open their popups
/// past the page), and `EDGE_LONG_ID` has a 400-character `/Contents` with
/// no space in it (its popup must wrap, not grow as wide as the line).
pub fn edge_annotations() -> Vec<u8> {
    let long = edge_long_contents();
    let content = "BT /F1 18 Tf 72 720 Td (Annotations at the page edges) Tj ET
";
    let objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 5 0 R /Annots [6 0 R 7 0 R 8 0 R] >>".to_string(),
        stream(content),
        "<< /Type /Annot /Subtype /Text /Rect [590 600 610 620] /Contents (Right edge note: this popup must stay inside the viewer.) /T (agent-edge) /Name /Note /Open false /F 4 >>".to_string(),
        "<< /Type /Annot /Subtype /Text /Rect [300 2 320 22] /Contents (Bottom edge note: this popup must stay inside the viewer.) /T (agent-edge) /Name /Note /Open false /F 4 >>".to_string(),
        format!("<< /Type /Annot /Subtype /Text /Rect [72 400 92 420] /Contents ({long}) /T (agent-edge) /Name /Note /Open false /F 4 >>"),
    ];
    assemble(&objs)
}

/// `EDGE_LONG_ID`'s contents: 400 characters, no space or other break.
pub fn edge_long_contents() -> String {
    "LongUnbrokenLine".repeat(25)
}

/// One page of Japanese set in a non-embedded CID font (Adobe-Japan1,
/// `UniJIS-UCS2-H`), the shape PyMuPDF's "japan" font produces: pdf.js
/// needs the bundled cmaps and a fallback font to show and extract it.
pub fn japanese() -> Vec<u8> {
    // "日本語のページ" as UTF-16BE hex.
    let text = "65E5672C8A9E306E30DA30FC30B8";
    let objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_string(),
        "<< /Type /Font /Subtype /Type0 /BaseFont /KozMinPr6N-Regular /Encoding /UniJIS-UCS2-H /DescendantFonts [<< /Type /Font /Subtype /CIDFontType0 /BaseFont /KozMinPr6N-Regular /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 6 >> /FontDescriptor << /Type /FontDescriptor /FontName /KozMinPr6N-Regular /Flags 4 /FontBBox [-195 -272 1110 986] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 740 /StemV 80 >> /DW 1000 >>] >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 5 0 R >>".to_string(),
        stream(&format!("BT /F1 24 Tf 72 700 Td <{text}> Tj ET")),
    ];
    assemble(&objs)
}

/// Bytes that are not a PDF at all (pdf.js rejects them).
pub fn broken() -> Vec<u8> {
    b"%PDF-1.4\nthis is not a pdf\n%%EOF\n".to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_xref_offsets_point_at_the_objects() {
        let pdf = simple_text(2);
        // Map every non-ASCII byte to one ASCII char so string offsets are byte offsets
        // (`from_utf8_lossy` would widen the binary comment line and shift them).
        let text: String = pdf
            .iter()
            .map(|&b| if b < 0x80 { b as char } else { '?' })
            .collect();
        let start = text.rfind("startxref\n").unwrap() + "startxref\n".len();
        let xref: usize = text[start..].lines().next().unwrap().parse().unwrap();
        assert!(
            text[xref..].starts_with("xref\n0 "),
            "{}",
            &text[xref..xref + 10]
        );
        let first = text.find("1 0 obj").unwrap();
        assert!(text[xref..].contains(&format!("{first:010} 00000 n")));
        assert_eq!(text.matches("/Type /Page ").count(), 2);
        assert!(text.contains("/MediaBox [0 0 612 792]"));
        assert!(annotated().len() > 500 && japanese().len() > 300 && broken().len() < 100);
    }

    #[test]
    fn edge_annotations_holds_three_text_notes_at_the_edges_with_a_valid_xref() {
        let pdf = edge_annotations();
        let text: String = pdf
            .iter()
            .map(|&b| if b < 0x80 { b as char } else { '?' })
            .collect();
        assert_eq!(text.matches("/Subtype /Text").count(), 3);
        assert_eq!(text.matches("/T (agent-edge)").count(), 3);
        assert!(text.contains("/Annots [6 0 R 7 0 R 8 0 R]"));
        for (id, rect) in [
            (EDGE_RIGHT_ID, "/Rect [590 600 610 620]"),
            (EDGE_BOTTOM_ID, "/Rect [300 2 320 22]"),
            (EDGE_LONG_ID, "/Rect [72 400 92 420]"),
        ] {
            let n = id.trim_end_matches('R');
            let at = text
                .find(&format!(
                    "
{n} 0 obj
"
                ))
                .unwrap();
            assert!(text[at..].contains(rect), "object {n}");
        }
        let long = edge_long_contents();
        assert!(long.len() >= 300 && !long.contains(char::is_whitespace));
        assert!(text.contains(&format!("/Contents ({long})")));
        let start = text
            .rfind(
                "startxref
",
            )
            .unwrap()
            + "startxref
"
            .len();
        let xref: usize = text[start..].lines().next().unwrap().parse().unwrap();
        for (i, line) in text[xref..]
            .lines()
            .skip(3)
            .take_while(|l| l.ends_with(" n "))
            .enumerate()
        {
            let off: usize = line[..10].parse().unwrap();
            assert!(text[off..].starts_with(&format!("{} 0 obj", i + 1)));
        }
    }

    #[test]
    fn simple_text_sized_sets_every_page_height_and_keeps_the_xref_valid() {
        let pdf = simple_text_sized(3, 1200);
        let text: String = pdf
            .iter()
            .map(|&b| if b < 0x80 { b as char } else { '?' })
            .collect();
        assert_eq!(text.matches("/MediaBox [0 0 612 1200]").count(), 3);
        assert_eq!(text.matches("/MediaBox").count(), 3);
        assert_eq!(text.matches("/Type /Page ").count(), 3);
        let start = text.rfind("startxref\n").unwrap() + "startxref\n".len();
        let xref: usize = text[start..].lines().next().unwrap().parse().unwrap();
        assert!(text[xref..].starts_with("xref\n0 "));
        // Every object offset in the table points at "<n> 0 obj".
        for (i, line) in text[xref..]
            .lines()
            .skip(3)
            .take_while(|l| l.ends_with(" n "))
            .enumerate()
        {
            let off: usize = line[..10].parse().unwrap();
            assert!(
                text[off..].starts_with(&format!("{} 0 obj", i + 1)),
                "object {}",
                i + 1
            );
        }
    }
}
