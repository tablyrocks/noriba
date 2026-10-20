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
    assemble(&text_page_objects(pages, height))
}

/// The objects of `simple_text_sized`: catalog, pages, font, then a content
/// stream and a page per page (so page `p` is object `3 + 2p`).
fn text_page_objects(pages: u32, height: u32) -> Vec<String> {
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
    objs
}

/// `simple_text` (`pages >= 2`) with bookmarks: "Chapter One" -> page 1 and
/// "Chapter Two" -> page 2, which has one child "Section 2.1" -> page 2.
pub fn with_outline(pages: u32) -> Vec<u8> {
    assert!(pages >= 2, "the outline points at pages 1 and 2");
    let mut objs = text_page_objects(pages, 792);
    let root = objs.len() + 1;
    let (one, two, section) = (root + 1, root + 2, root + 3);
    let dest = |page: u32| format!("/Dest [{} 0 R /XYZ 0 792 null]", 3 + 2 * page);
    objs[0] = format!("<< /Type /Catalog /Pages 2 0 R /Outlines {root} 0 R >>");
    objs.push(format!(
        "<< /Type /Outlines /First {one} 0 R /Last {two} 0 R /Count 3 >>"
    ));
    objs.push(format!(
        "<< /Title (Chapter One) /Parent {root} 0 R /Next {two} 0 R {} >>",
        dest(1)
    ));
    objs.push(format!(
        "<< /Title (Chapter Two) /Parent {root} 0 R /Prev {one} 0 R /First {section} 0 R /Last {section} 0 R /Count 1 {} >>",
        dest(2)
    ));
    objs.push(format!(
        "<< /Title (Section 2.1) /Parent {two} 0 R {} >>",
        dest(2)
    ));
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

/// The object ids (`<n>R`) of `edge_annotations`' Text notes.
pub const EDGE_RIGHT_ID: &str = "6R";
pub const EDGE_BOTTOM_ID: &str = "7R";
pub const EDGE_LONG_ID: &str = "8R";
/// The note whose Popup (object 10) is `/Open true`: shown on load.
pub const EDGE_OPEN_ID: &str = "9R";
pub const EDGE_CENTRE_ID: &str = "11R";

/// One 612 x 792 pt page of Text (sticky note) annotations by `agent-edge`,
/// no appearance streams: `EDGE_RIGHT_ID` touches the right edge,
/// `EDGE_BOTTOM_ID` the bottom edge (pdf.js would open their popups past
/// the page), `EDGE_LONG_ID` has a 400-character `/Contents` with no space
/// in it (its popup must wrap, not grow as wide as the line),
/// `EDGE_OPEN_ID` at the right edge has a `/Popup` (object 10) that is
/// `/Open true` (shown as soon as the layer renders), and `EDGE_CENTRE_ID`
/// sits mid-page with a comment long enough that a narrow viewer has room
/// on neither side of it.
pub fn edge_annotations() -> Vec<u8> {
    let long = edge_long_contents();
    let content = "BT /F1 18 Tf 72 740 Td (Annotations at the page edges) Tj ET\n";
    let objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 5 0 R /Annots [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R] >>".to_string(),
        stream(content),
        "<< /Type /Annot /Subtype /Text /Rect [590 600 610 620] /Contents (Right edge note: this popup must stay inside the viewer.) /T (agent-edge) /Name /Note /Open false /F 4 >>".to_string(),
        "<< /Type /Annot /Subtype /Text /Rect [300 2 320 22] /Contents (Bottom edge note: this popup must stay inside the viewer.) /T (agent-edge) /Name /Note /Open false /F 4 >>".to_string(),
        format!("<< /Type /Annot /Subtype /Text /Rect [72 400 92 420] /Contents ({long}) /T (agent-edge) /Name /Note /Open false /F 4 >>"),
        "<< /Type /Annot /Subtype /Text /Rect [590 690 610 710] /Contents (Open note: left open by its author, shown on load.) /T (agent-edge) /Name /Note /Popup 10 0 R /F 4 >>".to_string(),
        "<< /Type /Annot /Subtype /Popup /Rect [612 590 812 710] /Parent 9 0 R /Open true /F 4 >>".to_string(),
        "<< /Type /Annot /Subtype /Text /Rect [296 500 316 520] /Contents (Centre note: a comment of a few dozen words, long enough that a narrow viewer has no room for its popup on either side of the note, so it must go below or above the note and never over it.) /T (agent-edge) /Name /Note /Open false /F 4 >>".to_string(),
    ];
    assemble(&objs)
}

/// The note of `open_popup_on_last_page` whose Popup (object 5) is open.
pub const LAST_PAGE_OPEN_ID: &str = "4R";

/// `pages` pages of `simple_text`-like text; the last one carries a Text
/// note at its right edge whose `/Popup` is `/Open true`. Its annotation
/// layer is built only when the page comes near the viewport, long after
/// the load's resizes.
pub fn open_popup_on_last_page(pages: u32) -> Vec<u8> {
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        String::new(), // pages, filled below
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        "<< /Type /Annot /Subtype /Text /Rect [590 690 610 710] /Contents (Open note on the last page: left open by its author.) /T (agent-edge) /Name /Note /Popup 5 0 R /F 4 >>".to_string(),
        "<< /Type /Annot /Subtype /Popup /Rect [612 590 812 710] /Parent 4 0 R /Open true /F 4 >>".to_string(),
    ];
    let mut kids = Vec::new();
    for p in 1..=pages {
        objs.push(stream(&format!(
            "BT /F1 24 Tf 72 720 Td (Page {p}) Tj ET\n"
        )));
        let content_id = objs.len();
        let annots = if p == pages {
            " /Annots [4 0 R 5 0 R]"
        } else {
            ""
        };
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R{annots} >>"
        ));
        kids.push(format!("{} 0 R", objs.len()));
    }
    objs[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {pages} >>",
        kids.join(" ")
    );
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
    fn edge_annotations_holds_its_notes_and_open_popup_with_a_valid_xref() {
        let pdf = edge_annotations();
        let text: String = pdf
            .iter()
            .map(|&b| if b < 0x80 { b as char } else { '?' })
            .collect();
        assert_eq!(text.matches("/Subtype /Text").count(), 5);
        assert_eq!(text.matches("/T (agent-edge)").count(), 5);
        assert!(text.contains("/Annots [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R]"));
        for (id, rect) in [
            (EDGE_RIGHT_ID, "/Rect [590 600 610 620]"),
            (EDGE_BOTTOM_ID, "/Rect [300 2 320 22]"),
            (EDGE_LONG_ID, "/Rect [72 400 92 420]"),
            (EDGE_OPEN_ID, "/Rect [590 690 610 710]"),
            (EDGE_CENTRE_ID, "/Rect [296 500 316 520]"),
        ] {
            let n = id.trim_end_matches('R');
            let at = text.find(&format!("\n{n} 0 obj\n")).unwrap();
            assert!(text[at..].contains(rect), "object {n}");
        }
        let open = text.find("\n9 0 obj\n").unwrap();
        assert!(text[open..].contains("/Popup 10 0 R"));
        let popup = text.find("\n10 0 obj\n").unwrap();
        assert!(
            text[popup..]
                .contains("/Subtype /Popup /Rect [612 590 812 710] /Parent 9 0 R /Open true")
        );
        let long = edge_long_contents();
        assert!(long.len() >= 300 && !long.contains(char::is_whitespace));
        assert!(text.contains(&format!("/Contents ({long})")));
        let start = text.rfind("startxref\n").unwrap() + "startxref\n".len();
        let xref: usize = text[start..].lines().next().unwrap().parse().unwrap();
        let mut objects = 0;
        for (i, line) in text[xref..]
            .lines()
            .skip(3)
            .take_while(|l| l.ends_with(" n "))
            .enumerate()
        {
            let off: usize = line[..10].parse().unwrap();
            assert!(text[off..].starts_with(&format!("{} 0 obj", i + 1)));
            objects += 1;
        }
        assert_eq!(objects, 11);
    }

    #[test]
    fn open_popup_on_last_page_puts_the_open_popup_on_the_last_page_only() {
        let pdf = open_popup_on_last_page(4);
        let text: String = pdf
            .iter()
            .map(|&b| if b < 0x80 { b as char } else { '?' })
            .collect();
        assert_eq!(text.matches("/Type /Page ").count(), 4);
        assert_eq!(text.matches("/Annots [4 0 R 5 0 R]").count(), 1);
        let last = text.rfind("/Type /Page ").unwrap();
        assert!(text[last..].contains("/Annots [4 0 R 5 0 R]"));
        let note = text.find("\n4 0 obj\n").unwrap();
        assert!(text[note..].contains("/Subtype /Text /Rect [590 690 610 710]"));
        assert!(text[note..].contains("/Popup 5 0 R"));
        let popup = text.find("\n5 0 obj\n").unwrap();
        assert!(
            text[popup..]
                .contains("/Subtype /Popup /Rect [612 590 812 710] /Parent 4 0 R /Open true")
        );
        assert_eq!(LAST_PAGE_OPEN_ID, "4R");
        let start = text.rfind("startxref\n").unwrap() + "startxref\n".len();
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

    #[test]
    fn the_bookmarked_pdf_has_an_outline_and_a_valid_xref() {
        let bytes = with_outline(3);
        let text: String = bytes
            .iter()
            .map(|&b| if b < 0x80 { b as char } else { '?' })
            .collect();
        assert!(text.contains("/Type /Outlines"));
        assert!(text.contains("/Title (Chapter One)"));
        assert!(text.contains("/Title (Chapter Two)"));
        assert!(text.contains("/Title (Section 2.1)"));
        assert!(text.contains("/Count 3"));
        assert!(text.contains("/Outlines 10 0 R"));
        // Pages 1 and 2 are objects 5 and 7.
        assert_eq!(text.matches("/Dest [5 0 R /XYZ 0 792 null]").count(), 1);
        assert_eq!(text.matches("/Dest [7 0 R /XYZ 0 792 null]").count(), 2);
        let start = text.rfind("startxref\n").unwrap() + "startxref\n".len();
        let xref: usize = text[start..].lines().next().unwrap().parse().unwrap();
        let mut objects = 0;
        for (i, line) in text[xref..]
            .lines()
            .skip(3)
            .take_while(|l| l.ends_with(" n "))
            .enumerate()
        {
            let off: usize = line[..10].parse().unwrap();
            assert!(text[off..].starts_with(&format!("{} 0 obj", i + 1)));
            objects += 1;
        }
        assert_eq!(objects, 13);
    }
}
