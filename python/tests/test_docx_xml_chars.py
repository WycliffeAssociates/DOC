"""`docx_check.illegal_xml_chars`: a Word file must open, so every XML part of it may hold only XML 1.0 characters (#x9, #xA, #xD, #x20-#xD7FF, #xE000-#xFFFD, #x10000-#x10FFFF).
A control character (U+000C was the real one: a form feed in a Russian note), U+FFFE and U+FFFF are said with their code point, part, line and column, the way Word says it; a lone surrogate
cannot be written in UTF-8 and shows as a part that is not UTF-8; a part that is not well formed is said. A clean file, with every kind of allowed character, passes.
Run from the repository root: `python -m pytest python/tests`. mypy --strict clean, no typing.Any."""

from __future__ import annotations

import io
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent / "ci"))
import docx_check  # noqa: E402

NS = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'


def part(text: str) -> bytes:
    return f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:body></w:document>'.encode()


def problems(text: str) -> list[str]:
    return docx_check.illegal_xml_chars({"word/document.xml": part(text), "word/styles.xml": part("ok"), "[Content_Types].xml": b"<Types/>", "word/media/image1.png": b"\x00\x01binary"})


def test_a_form_feed_is_found_with_its_place() -> None:
    found = problems("for you.\n\x0c# After the research")
    assert len(found) == 1
    assert found[0].startswith("word/document.xml: U+000C ") and "line 2" in found[0] and "column 1" in found[0], found


def test_a_control_character_and_the_two_noncharacters_are_each_found() -> None:
    for ch, cp in (("\x00", "U+0000"), ("\x01", "U+0001"), ("\x1f", "U+001F"), ("￾", "U+FFFE"), ("￿", "U+FFFF")):
        found = problems(f"a{ch}b")
        assert len(found) == 1 and cp in found[0], (cp, found)
    assert docx_check.illegal_xml_char_set({"word/document.xml": part("a\x0cb￾c\x0c")}) == {"\x0c", "￾"}


def test_a_lone_surrogate_cannot_be_in_utf8_and_is_a_part_that_is_not_utf8() -> None:
    raw = b'<?xml version="1.0"?><a>x\xed\xa0\x80y</a>'  # U+D800 as UTF-8 bytes, which is not UTF-8
    found = docx_check.illegal_xml_chars({"word/document.xml": raw})
    assert len(found) == 1 and "not UTF-8" in found[0], found


def test_a_part_that_is_not_well_formed_is_said() -> None:
    found = docx_check.illegal_xml_chars({"word/document.xml": b"<a><b></a>"})
    assert len(found) == 1 and "does not parse" in found[0], found


def test_every_allowed_character_passes_and_binary_parts_are_not_read() -> None:
    allowed = "tab\there\nnew line\r\n   \u0085 ퟿  � \U00010000 \U0010ffff \U0001f600 हिन्दी Русский ﷐"
    assert problems(allowed) == []


def test_a_docx_file_is_read_part_by_part_and_the_check_runs_first(tmp_path: Path) -> None:
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w") as z:
        z.writestr("word/document.xml", part("a\x0cb"))
        z.writestr("word/_rels/document.xml.rels", "<Relationships/>")
    path = tmp_path / "bad.docx"
    path.write_bytes(buf.getvalue())
    result = docx_check.run_all(path)
    assert list(result) == ["xml_chars"] and "U+000C" in result["xml_chars"][0], result
    assert docx_check.main([str(path)]) == 1
