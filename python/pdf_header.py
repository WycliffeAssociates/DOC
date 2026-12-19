"""The running header of each page of a PDF, read back from the glyph positions, and the first page that has one compared with the docx (the reference).

    python pdf_header.py DOCUMENT.docx DOCUMENT.pdf [FIRST LAST [books]]

The docx's running header is *Book, tab, resource name, tab, chapter* (`word/header*.xml`); the first section after the title pages names the resource. The PDF's header is
three margin boxes on the line 0.5 in from the top edge (`doc-look` `page_css`): the book at the left, the resource in the middle, the chapter at the right. Neither engine
may show the book name or nothing where Word shows the resource: `check_first_header_page` is that comparison, for WeasyPrint and for Prince alike. The book at the left is
the book of the page: `check_header_books` holds the names the pages carry, in order, to the names of the docx's sections (a document of two books, or of one book in two
languages, names each in turn).
mypy --strict clean, no typing.Any.
"""

from __future__ import annotations

import importlib
import io
import re
import sys
import zipfile
from dataclasses import dataclass
from pathlib import Path
from typing import Protocol
from xml.etree import ElementTree as ET

W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
R = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"
#: the header text sits 0.5 in from the top edge (the box's padding-top), 12 pt high: everything above 1 in is the header band. A glyph is in the band when it lies
#: wholly above that line: the raised caller of a note that opens a page starts a little above the text margin and is text of the page, not of the header
HEADER_BAND_PT = 72.0
#: the text margin (1 in) of the page; a cluster that starts there is the left box, one that ends there the right box
MARGIN_PT = 72.0
EDGE_TOLERANCE_PT = 6.0
#: a gap wider than this between two glyphs of the header band separates two boxes (a word space is 3.4 pt at 12 pt)
BOX_GAP_PT = 18.0


class Page(Protocol):
    @property
    def chars(self) -> list[dict[str, object]]: ...
    @property
    def width(self) -> float: ...


class Pdf(Protocol):
    @property
    def pages(self) -> list[Page]: ...
    def close(self) -> None: ...


class PdfPlumber(Protocol):
    def open(self, path_or_fp: Path | io.BytesIO) -> Pdf: ...


@dataclass(frozen=True)
class Header:
    """The three boxes of one page's running header; an empty string is an empty box."""

    page: int
    left: str
    centre: str
    right: str

    def any(self) -> bool:
        return bool(self.left or self.centre or self.right)

    def line(self) -> str:
        return " | ".join((self.left, self.centre, self.right))


def _number(c: dict[str, object], key: str) -> float:
    v = c.get(key)
    assert isinstance(v, (int, float)), (key, v)
    return float(v)


def _boxes(chars: list[dict[str, object]], width: float) -> tuple[str, str, str]:
    """Cluster the glyphs of the header band into boxes by their gaps and name each box by where it sits: the one that starts at the left margin is the book, the one that
    ends at the right margin the chapter, any other the resource."""
    band = sorted((c for c in chars if _number(c, "bottom") <= HEADER_BAND_PT and str(c.get("text", "")) != ""), key=lambda c: _number(c, "x0"))
    clusters: list[list[dict[str, object]]] = []
    for c in band:
        if clusters and _number(c, "x0") - _number(clusters[-1][-1], "x1") <= BOX_GAP_PT:
            clusters[-1].append(c)
        else:
            clusters.append([c])
    left = centre = right = ""
    for cl in clusters:
        text = re.sub(r"\s+", " ", "".join(str(c["text"]) for c in cl)).strip()
        x0, x1 = _number(cl[0], "x0"), _number(cl[-1], "x1")
        if abs(x0 - MARGIN_PT) <= EDGE_TOLERANCE_PT and not left:
            left = text
        elif abs(x1 - (width - MARGIN_PT)) <= EDGE_TOLERANCE_PT:
            right = text
        else:
            centre = f"{centre} {text}".strip()
    return left, centre, right


def headers(pdf: Path, first: int = 1, last: int = 8) -> list[Header]:
    """The header of pages `first` to `last` (1-based, as printed), fewer when the PDF is shorter."""
    plumber: PdfPlumber = importlib.import_module("pdfplumber")
    doc = plumber.open(pdf)
    try:
        out: list[Header] = []
        for n in range(first, min(last, len(doc.pages)) + 1):
            page = doc.pages[n - 1]
            out.append(Header(n, *_boxes(page.chars, page.width)))
        return out
    finally:
        doc.close()


def _header_text(xml: bytes) -> list[str]:
    """The text of a header part split at its tabs: book, resource name, then the chapter field's result."""
    root = ET.fromstring(xml)
    parts: list[str] = [""]
    for el in root.iter():
        if el.tag == f"{W}tab":
            parts.append("")
        elif el.tag == f"{W}t" and el.text:
            parts[-1] += el.text
    return [p.strip() for p in parts]


def docx_first_body_header(docx: bytes) -> tuple[str, str] | None:
    """(book, resource name) of the running header the docx has on its first page that has one: the first section (in document order) whose header part has text. `None` when no
    section has one (a document without a running header)."""
    with zipfile.ZipFile(io.BytesIO(docx)) as z:
        rels = ET.fromstring(z.read("word/_rels/document.xml.rels"))
        target = {str(r.get("Id")): str(r.get("Target")) for r in rels}
        doc = ET.fromstring(z.read("word/document.xml"))
        for sect in doc.iter(f"{W}sectPr"):
            for ref in sect.findall(f"{W}headerReference"):
                rid = ref.get(f"{R}id")
                if rid is None or rid not in target:
                    continue
                text = _header_text(z.read("word/" + target[rid].removeprefix("/word/")))
                if len(text) >= 2 and text[0] and text[1]:
                    return text[0], text[1]
    return None


def _runs(names: list[str]) -> list[str]:
    """Each name once for each run of it, the empty ones left out: `["A", "A", "", "B", "A"]` is `["A", "B", "A"]`."""
    out: list[str] = []
    for n in names:
        if n and (not out or out[-1] != n):
            out.append(n)
    return out


def docx_header_books(docx: bytes) -> list[str]:
    """The book the running header of each section of the docx names, in document order, each name once for each run of sections that carry it: the books a reader of the Word
    file sees in the header as the pages go by (a document of Philemon and Jude: `["Philemon", "Jude"]`; of Luke in two languages: the two names of Luke)."""
    with zipfile.ZipFile(io.BytesIO(docx)) as z:
        rels = ET.fromstring(z.read("word/_rels/document.xml.rels"))
        target = {str(r.get("Id")): str(r.get("Target")) for r in rels}
        doc = ET.fromstring(z.read("word/document.xml"))
        names: list[str] = []
        for sect in doc.iter(f"{W}sectPr"):
            for ref in sect.findall(f"{W}headerReference"):
                rid = ref.get(f"{R}id")
                if rid is None or rid not in target:
                    continue
                text = _header_text(z.read("word/" + target[rid].removeprefix("/word/")))
                names.append(text[0] if text else "")
    return _runs(names)


def header_books(pages: list[Header]) -> list[str]:
    """The book the left box of each page names, each name once for each run of pages that carry it."""
    return _runs([h.left for h in pages])


def check_header_books(pages: list[Header], books: list[str]) -> list[str]:
    """The problems of the books the PDF's pages name against the docx's sections (`docx_header_books`): the same names in the same order. A PDF that names the first book on
    every page of a document of two books is reported."""
    got = header_books(pages)
    if got == books:
        return []
    return [f"the pages name the books {got!r} in their header's left box, the docx's sections name {books!r}"]


def first_header_page(pages: list[Header]) -> Header | None:
    """The first page whose header has any text (the title and license pages have none)."""
    return next((h for h in pages if h.any()), None)


def check_first_header_page(pages: list[Header], book: str, resource: str) -> list[str]:
    """The problems of the first page that carries a header against the docx's header: the book at the left and the resource's name in the middle (not the book name again, not
    nothing)."""
    first = first_header_page(pages)
    if first is None:
        return ["no page of the PDF has a running header in the pages read"]
    problems: list[str] = []
    if first.left != book:
        problems.append(f"page {first.page}: the header's left box is {first.left!r}, the docx's header names the book {book!r}")
    if first.centre != resource:
        problems.append(f"page {first.page}: the header's middle box is {first.centre!r}, the docx's header names the resource {resource!r} on its first page")
    return problems


def table(label: str, pages: list[Header]) -> list[str]:
    return [f"| {label} | {h.page} | {h.left} | {h.centre} | {h.right} |" for h in pages]


def main(argv: list[str]) -> int:
    docx = Path(argv[0]).read_bytes()
    pdf = Path(argv[1])
    first, last = (int(argv[2]), int(argv[3])) if len(argv) >= 4 else (1, 8)
    pages = headers(pdf, first, last)
    want = docx_first_body_header(docx)
    print("| | page | left | middle | right |\n|---|---:|---|---|---|")
    print("\n".join(table(pdf.name, pages)))
    if want is None:
        print("the docx has no running header")
        return 1
    problems = check_first_header_page(pages, *want)
    print(f"docx first header: book {want[0]!r}, resource {want[1]!r}")
    if len(argv) >= 5 and argv[4] == "books":
        # every page of the range against the books of the docx's sections (give the whole document as the range)
        problems += check_header_books(pages, docx_header_books(docx))
    for p in problems:
        print("PROBLEM:", p)
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
