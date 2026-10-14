"""Generate the test PDFs for the pdf.js spike (2026-10-14-pdfjs-wkwebview-spike-plan.md).

Usage:
    python -m venv target/spike/py && target/spike/py/bin/pip install pymupdf pypdf pillow
    target/spike/py/bin/python docs/superpowers/spikes/assets/2026-10-14-pdfjs-spike-make-pdfs.py target/spike/pdfs

Writes (never commit these):
    sample.pdf          4 pages of Latin text (S7: selection across pages)
    jp.pdf              3 pages of Japanese with the non-embedded "japan" font (S6)
    annots-pymupdf.pdf  Text / Highlight / FreeText / Square written by PyMuPDF (S8, with appearance streams)
    annots-pypdf.pdf    Text / Highlight written by pypdf (S8, no appearance streams)
    jpx.pdf             a JPEG 2000 image (S5: wasm decoder)
    big-1mb.pdf / big-30mb.pdf / big-100mb.pdf  noise images until the size is reached (S4)
"""
import io
import os
import sys

import pymupdf
from PIL import Image
from pypdf import PdfReader, PdfWriter
from pypdf.annotations import Highlight, Text
from pypdf.generic import ArrayObject, FloatObject

out = sys.argv[1] if len(sys.argv) > 1 else "target/spike/pdfs"
os.makedirs(out, exist_ok=True)


def path(name):
    return os.path.join(out, name)


LOREM = (
    "The quick brown fox jumps over the lazy dog. "
    "Pack my box with five dozen liquor jugs. "
    "How vexingly quick daft zebras jump! "
)

# sample.pdf: 4 pages of Latin text, a heading per page.
doc = pymupdf.open()
for p in range(1, 5):
    page = doc.new_page()
    page.insert_text((72, 80), f"Sample page {p}", fontsize=20, fontname="helv")
    y = 120
    for i in range(20):
        page.insert_text((72, y), f"p{p} line {i + 1}: {LOREM}"[:95], fontsize=10, fontname="helv")
        y += 16
doc.save(path("sample.pdf"))
doc.close()

# jp.pdf: Japanese with the built-in, non-embedded CJK font ("japan").
doc = pymupdf.open()
for p in range(1, 4):
    page = doc.new_page()
    page.insert_text((72, 80), f"日本語のページ {p}", fontsize=20, fontname="japan")
    y = 120
    for i in range(12):
        page.insert_text(
            (72, y),
            f"{p}-{i + 1} 吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。",
            fontsize=11,
            fontname="japan",
        )
        y += 20
doc.save(path("jp.pdf"))
doc.close()

# annots-pymupdf.pdf: 2 pages, annotations with appearance streams (PyMuPDF writes them).
doc = pymupdf.open()
page = doc.new_page()
page.insert_text((72, 80), "Annotated by PyMuPDF (page 1)", fontsize=16, fontname="helv")
r = page.insert_text((72, 120), "This sentence is highlighted by the agent.", fontsize=12, fontname="helv")
a = page.add_text_annot((300, 70), "Sticky note: please rewrite the intro.")
a.set_info(title="agent-claude")
a.update()
hits = page.search_for("highlighted by the agent")
h = page.add_highlight_annot(hits)
h.set_info(title="agent-codex", content="Highlight comment: cite the source here.")
h.update()
ft = page.add_freetext_annot(pymupdf.Rect(72, 160, 400, 200), "FreeText: TODO add a figure", fontsize=11)
ft.set_info(title="agent-claude")
ft.update()
sq = page.add_rect_annot(pymupdf.Rect(72, 220, 300, 300))
sq.set_info(title="agent-antigravity", content="Square: this block is wrong.")
sq.update()
page2 = doc.new_page()
page2.insert_text((72, 80), "Page 2 has one note.", fontsize=16, fontname="helv")
b = page2.add_text_annot((72, 120), "Second page note.")
b.set_info(title="agent-claude")
b.update()
doc.save(path("annots-pymupdf.pdf"))
doc.close()

# annots-pypdf.pdf: pypdf writes no appearance streams.
reader = PdfReader(path("sample.pdf"))
writer = PdfWriter()
writer.append(reader)
writer.add_annotation(page_number=0, annotation=Text(text="pypdf sticky note (no AP)", rect=(300, 700, 320, 720), open=False))
quad = ArrayObject([FloatObject(x) for x in (72, 690, 400, 690, 72, 676, 400, 676)])
writer.add_annotation(page_number=0, annotation=Highlight(rect=(72, 676, 400, 690), quad_points=quad))
with open(path("annots-pypdf.pdf"), "wb") as f:
    writer.write(f)

# jpx.pdf: a JPEG 2000 image.
img = Image.radial_gradient("L").resize((600, 400)).convert("RGB")
buf = io.BytesIO()
img.save(buf, format="JPEG2000")
doc = pymupdf.open()
page = doc.new_page()
page.insert_text((72, 60), "JPEG 2000 image below (JPXDecode)", fontsize=14, fontname="helv")
page.insert_image(pymupdf.Rect(72, 80, 472, 346), stream=buf.getvalue())
doc.save(path("jpx.pdf"))
doc.close()
# pypdf's image objects: check the XObject filters directly
xo = PdfReader(path("jpx.pdf")).pages[0]["/Resources"]["/XObject"]
print("jpx.pdf filters:", [str(xo[k].get("/Filter")) for k in xo])

# big-*.pdf: noise images until the file size is reached.
def big(name, target_bytes):
    doc = pymupdf.open()
    size = 0
    while size < target_bytes:
        page = doc.new_page()
        page.insert_text((72, 60), f"Big PDF page {doc.page_count}", fontsize=14, fontname="helv")
        noise = Image.frombytes("RGB", (900, 1200), os.urandom(900 * 1200 * 3))
        b = io.BytesIO()
        noise.save(b, format="JPEG", quality=95)
        page.insert_image(pymupdf.Rect(72, 80, 522, 680), stream=b.getvalue())
        size = len(doc.tobytes())
    doc.save(path(name))
    doc.close()
    print(name, os.path.getsize(path(name)), "bytes,", "pages:", pymupdf.open(path(name)).page_count)


big("big-1mb.pdf", 1 * 1024 * 1024)
big("big-30mb.pdf", 30 * 1024 * 1024)
big("big-100mb.pdf", 100 * 1024 * 1024)

for n in sorted(os.listdir(out)):
    print(f"{n:22} {os.path.getsize(path(n)):>12,} bytes")
