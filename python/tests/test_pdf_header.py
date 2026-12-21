"""The running header of the first page that has one names the resource, as the docx does, in WeasyPrint and in Prince.

The Word file is the reference: its first body section's header reads *Book, tab, resource, tab, chapter*, and Word shows it on the first page after the title pages. In the PDF the
resource was empty on that page in Prince (a string set on the page is not the page's `start` value there, and nothing had set it before) and was the book name again in
WeasyPrint (the book-name heading, the first of the page, set it). `pdf_look.lead_titles` presets the resource on the last front page and the headings that open the body no
longer set it. These tests run the real stylesheet through the engines that are installed (WeasyPrint always in CI, Prince when the `prince` command exists) and read the
headers back from the glyph positions (`pdf_header`). They are not vacuous: the document as it was, without the preset, is reported."""

from __future__ import annotations

import importlib
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Protocol

import pytest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE.parent / "docx"))
import gen_docx  # noqa: E402
import pdf_header  # noqa: E402
import pdf_look  # noqa: E402

GENERATED = "Generated on 2026-12-08 09:05:07"
BOOK = "Luke"
LINE = '<p class="line-space"></p>\n'
VERSE = '<p class="ulb-text"><sup class="vn">1</sup>' + "Since many have undertaken to compile an account of the things that have been fulfilled among us. " * 12 + "</p>\n"


def chapter(n: int) -> str:
    return f'<p class="ulb-chapter-num">{n}</p>\n{VERSE * 4}'


def body(first: str, *, book_heading: bool = True) -> str:
    """A document as the pipeline writes one: the book name, a line space, the first resource's title, the text (several pages), then the next resource."""
    head = f'<h1 class="resource-title">{BOOK}</h1>\n{LINE}' if book_heading else ""
    return head + f'<h1 class="resource-title">{first}</h1>\n' + "".join(chapter(n) for n in range(1, 5)) + LINE + '<h1 class="resource-title">Translation Notes</h1>\n' + "".join(f'<h4 class="tn-note">Note {n}</h4>\n<p class="indented">{"A long note. " * 30}</p>\n' for n in range(30))


class _Weasy(Protocol):
    def HTML(self, *, string: str) -> _Doc: ...  # noqa: N802


class _Doc(Protocol):
    def write_pdf(self, target: str) -> None: ...


def _weasy(html: str, pdf: Path) -> None:
    try:
        weasy: _Weasy = importlib.import_module("weasyprint")
        importlib.import_module("pdfplumber")
    except ImportError:
        pytest.skip("WeasyPrint and pdfplumber are needed for the PDF checks")
    weasy.HTML(string=html).write_pdf(str(pdf))


def _prince(html: str, pdf: Path) -> None:
    exe = shutil.which("prince")
    if exe is None:
        pytest.skip("Prince is not installed")
    try:
        importlib.import_module("pdfplumber")
    except ImportError:
        pytest.skip("pdfplumber is needed for the PDF checks")
    src = pdf.with_suffix(".html")
    src.write_text(html, encoding="utf-8")
    subprocess.run([exe, str(src), "-o", str(pdf)], check=True, capture_output=True)


ENGINES = {"weasyprint": _weasy, "prince": _prince}


def _docx(content: str) -> bytes:
    data, _warnings = gen_docx.build([{"content": content}], BOOK, "Cebuano: ULB for Luke", "English: ULB for Luke", 2026, GENERATED)
    return data


def _headers(engine: str, html: str, tmp_path: Path) -> list[pdf_header.Header]:
    pdf = tmp_path / f"{engine}.pdf"
    ENGINES[engine](html, pdf)
    return pdf_header.headers(pdf, 1, 6)


@pytest.mark.parametrize("engine", sorted(ENGINES))
@pytest.mark.parametrize("first", ["Unlocked Literal Bible", "Translation Words"])
def test_the_first_page_with_a_header_names_the_resource_as_the_docx_does(engine: str, first: str, tmp_path: Path) -> None:
    content = body(first)
    want = pdf_header.docx_first_body_header(_docx(content))
    assert want == (BOOK, first), "the Word reference: the book, then the resource's title (the last of the run of titles)"
    pages = _headers(engine, pdf_look.pdf_document(content, BOOK, "Cebuano: ULB for Luke", "English: ULB for Luke", 2026, GENERATED), tmp_path)
    assert [h.any() for h in pages[:2]] == [False, False], "the title page and the license page have no header"
    assert pdf_header.first_header_page(pages) == pages[2], pages
    assert pdf_header.check_first_header_page(pages, *want) == [], pages
    assert pages[2].right != "", "the chapter box is unchanged: the chapter number of the page"
    assert pages[3].centre == first, "and it stays the resource of the following pages"


@pytest.mark.parametrize("engine", sorted(ENGINES))
def test_a_document_that_opens_with_the_resource_title_alone_has_it_on_the_first_page_too(engine: str, tmp_path: Path) -> None:
    content = body("Unlocked Literal Bible", book_heading=False)
    pages = _headers(engine, pdf_look.pdf_document(content, BOOK, "A", "B", 2026), tmp_path)
    assert pdf_header.check_first_header_page(pages, BOOK, "Unlocked Literal Bible") == [], pages


@pytest.mark.parametrize("engine", sorted(ENGINES))
def test_the_check_is_not_vacuous_the_document_without_the_preset_is_reported(engine: str, tmp_path: Path) -> None:
    """The headings of the run set the resource as they did (and no preset): Prince has no resource on the first page, WeasyPrint the book name."""
    content = body("Unlocked Literal Bible")
    html = pdf_look.pdf_document(content, BOOK, "A", "B", 2026)
    old = html.replace(' title-lead"', '"').replace('<span class="resource-preset">Unlocked Literal Bible</span>\n', "")
    assert old != html and "resource-preset\">" not in old
    pages = _headers(engine, old, tmp_path)
    problems = pdf_header.check_first_header_page(pages, BOOK, "Unlocked Literal Bible")
    assert len(problems) == 1 and "middle box" in problems[0], (pages, problems)
    assert pages[2].centre == ("" if engine == "prince" else BOOK)


def test_the_preset_is_the_last_title_of_the_run_and_the_run_stops_at_the_first_content() -> None:
    marked = pdf_look.lead_titles(body("Unlocked Literal Bible"))
    assert marked is not None and marked[1] == "Unlocked Literal Bible"
    assert marked[0].count(' title-lead"') == 2 and marked[0].count('<h1 class="resource-title">') == 1
    assert pdf_look.lead_titles('<p class="ulb-text">x</p><h1 class="resource-title">T</h1>') is None
    assert pdf_look.lead_titles("") is None
    doc = pdf_look.pdf_document(body("Unlocked Literal Bible"), BOOK, "A", "B", 2026)
    assert doc.count('<span class="resource-preset">') == 1 and doc.index("resource-preset\">") < doc.index("</div><h1 ")


def test_the_reader_finds_the_boxes_of_the_docx_header() -> None:
    assert pdf_header.docx_first_body_header(_docx(body("Translation Notes"))) == (BOOK, "Translation Notes")


def test_a_run_inside_the_wrappers_of_a_right_to_left_document_is_found() -> None:
    """The Rust writer wraps each part of a right-to-left document in a `div` (`part_html`); the run is found through the wrappers (the Rust test of the same name)."""
    t = '<h1 class="resource-title">'
    wrapped = f'<div class="ltr" dir="ltr">{t}Lucas</h1></div>\n<div class="ltr" dir="ltr"><p class="line-space"></p></div><div class="rtl" dir="rtl">{t}Notes</h1></div><div class="rtl" dir="rtl"><p class="ulb-chapter-num">1</p></div>'
    found = pdf_look.lead_titles(wrapped)
    assert found is not None and found[1] == "Notes" and found[0].count(' title-lead"') == 2


def _book_parts(name: str, chapters: int) -> list[dict[str, object]]:
    """The parts of one book as the pipeline writes them, each with the book's name: its heading, the resource's title, the chapters (several pages)."""
    parts: list[dict[str, object]] = [
        {"content": f'<h1 class="resource-title">{name}</h1>\n', "book_name": name},
        {"content": LINE, "book_name": name},
        {"content": '<h1 class="resource-title">Unlocked Literal Bible</h1>\n', "book_name": name},
    ]
    for n in range(1, chapters + 1):
        parts.append({"content": f'<p class="ulb-chapter-num">{n}</p>\n' + VERSE.replace("Since many", f"{name}text since many") * 4, "book_name": name})
    parts.append({"content": LINE})
    return parts


TWO_BOOKS: list[dict[str, object]] = [*_book_parts("Philemon", 3), *_book_parts("Jude", 3), *_book_parts("Lucas", 2)]


def _page_books(pdf: Path) -> list[set[str]]:
    """The books whose text is on each page (the marked words of `_book_parts`)."""
    plumber: pdf_header.PdfPlumber = importlib.import_module("pdfplumber")
    doc = plumber.open(pdf)
    try:
        out: list[set[str]] = []
        for page in doc.pages:
            text = "".join(str(c.get("text", "")) for c in page.chars if float(str(c.get("top", 0))) >= pdf_header.HEADER_BAND_PT)
            out.append({b for b in ("Philemon", "Jude", "Lucas") if f"{b}text" in text})
        return out
    finally:
        doc.close()


@pytest.mark.parametrize("engine", sorted(ENGINES))
def test_each_page_names_the_book_it_starts_in_as_the_sections_of_the_docx_do(engine: str, tmp_path: Path) -> None:
    """A document of three books (F1 of the second review): the left box of every page is the book of the text the page starts with, in WeasyPrint and in Prince, and the names
    follow each other as the header parts of the Word file's sections do. Before, every page carried the first book's name."""
    data, _warnings = gen_docx.build(TWO_BOOKS, "Philemon", "A", "B", 2026, GENERATED)
    books = pdf_header.docx_header_books(data)
    assert books == ["Philemon", "Jude", "Lucas"], "the Word reference: a header part for each book"
    html = pdf_look.pdf_document(pdf_look.look_body(TWO_BOOKS), "Philemon", "A", "B", 2026, GENERATED)
    assert html.count('class="book-set"') == 2
    pdf = tmp_path / f"{engine}.pdf"
    ENGINES[engine](html, pdf)
    pages = pdf_header.headers(pdf, 1, 1000)
    assert pdf_header.check_header_books(pages, books) == [], pages
    on_page = _page_books(pdf)
    assert len(on_page) == len(pages) and len(pages) >= 8, "each book runs over more than one page"
    seen: list[str] = []
    for h, here in zip(pages[2:], on_page[2:]):
        # the page's own book is on it, and a book not seen before is on a page only together with the book the page starts in (the one before it)
        assert h.left in here, (h, here)
        new = [b for b in here if b not in seen]
        assert new in ([], [h.left]) or (len(here) == 2 and seen and h.left == seen[-1]), (h, here, seen)
        seen += [b for b in ("Philemon", "Jude", "Lucas") if b in here and b not in seen]
    assert seen == books


@pytest.mark.parametrize("engine", sorted(ENGINES))
def test_the_book_check_is_not_vacuous_one_name_for_the_whole_body_is_reported(engine: str, tmp_path: Path) -> None:
    """The stylesheet as it was (one name set on `body`, read as the page's first): every page names the first book, and the check says so."""
    html = pdf_look.pdf_document(pdf_look.look_body(TWO_BOOKS), "Philemon", "A", "B", 2026, GENERATED)
    old = html.replace('div.front { string-set: book "Philemon"; }', 'body { string-set: book "Philemon"; }').replace("content: string(book, start);", "content: string(book);").replace("div.book-set { string-set: book attr(data-book); }\n", "")
    assert old != html and "book-set {" not in old and "string(book, start)" not in old
    pdf = tmp_path / f"{engine}.pdf"
    ENGINES[engine](old, pdf)
    pages = pdf_header.headers(pdf, 1, 1000)
    assert pdf_header.header_books(pages) == ["Philemon"], pages
    problems = pdf_header.check_header_books(pages, ["Philemon", "Jude", "Lucas"])
    assert len(problems) == 1 and "['Philemon']" in problems[0], problems


def test_the_body_has_a_marker_where_the_book_changes_and_nowhere_else() -> None:
    parts: list[dict[str, object]] = [
        {"content": "<p>a</p>", "book_name": "Luke"},
        {"content": "<p>b</p>"},
        {"content": "<p>c</p>", "book_name": "Luke"},
        {"content": "<p>d</p>", "book_name": 'Luc & "x" <1>'},
        {"content": 5, "book_name": "Not a part"},
        {"content": "<p>e</p>", "book_name": ""},
    ]
    assert pdf_look.look_body(parts) == '<p>a</p><p>b</p><p>c</p><div class="book-set" data-book="Luc &amp; &quot;x&quot; &lt;1&gt;"></div><p>d</p><p>e</p>'
    assert pdf_look.look_body([{"content": "<p>a</p>"}, {"content": "<p>b</p>", "book_name": "Jude"}]) == "<p>a</p><p>b</p>", "the first name is the document's"


def test_the_names_of_the_sections_and_of_the_pages_are_runs() -> None:
    pages = [pdf_header.Header(n, left, "", "") for n, left in enumerate(["", "", "Luke", "Luke", "Luc", "", "Luc", "Luke"], 1)]
    assert pdf_header.header_books(pages) == ["Luke", "Luc", "Luke"]
    assert pdf_header.check_header_books(pages, ["Luke", "Luc", "Luke"]) == []
    assert pdf_header.check_header_books(pages, ["Luke", "Luc"]) != []


def test_a_raised_caller_that_opens_the_page_is_not_read_into_the_header() -> None:
    """Page 665 of the Luke document as Prince 16.1 set it in CI: the page starts with a note, whose raised caller `1` (5.2 pt) has its top half a point above the text
    margin, at the left margin, straight under the book. The header is the line above the margin; the caller is text of the page."""

    def glyph(text: str, x0: float, top: float, size: float) -> dict[str, object]:
        return {"text": text, "x0": x0, "x1": x0 + size * 0.55, "top": top, "bottom": top + size}

    header = [glyph(ch, 72.0 + 7.0 * i, 40.3, 12.0) for i, ch in enumerate("Luke")] + [glyph(ch, 526.4 + 7.0 * i, 40.3, 12.0) for i, ch in enumerate("18")]  # the chapter ends at the right margin (540 pt)
    caller = [glyph("1", 72.0, 71.5, 5.2)]
    body = [glyph(ch, 77.3 + 5.0 * i, 73.6, 9.0) for i, ch in enumerate("Some")]
    assert pdf_header._boxes(header + caller + body, 612.0) == ("Luke", "", "18")
