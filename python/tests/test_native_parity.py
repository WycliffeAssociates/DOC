"""Tests of `ci/native_parity.py` on small junit files. mypy --strict clean, no typing.Any."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent.parent / "ci"))
import e2e_table  # noqa: E402
import native_parity  # noqa: E402

PY = """<testsuites><testsuite>
<testcase classname="tests.e2e.doc.test_api" name="test_a"/>
<testcase classname="tests.e2e.doc.test_api" name="test_b[x-y]"><skipped message="unconditional skip"/></testcase>
<testcase classname="tests.e2e.doc.test_api" name="test_c"/>
<testcase classname="" name="tests.e2e.doc.test_skipped_module"><skipped message="Skipping this module"/></testcase>
</testsuite></testsuites>"""

NATIVE = """<testsuites><testsuite>
<testcase classname="tests.e2e.doc.test_api" name="test_a"/>
<testcase classname="tests.e2e.doc.test_api" name="test_b[x-y]"><skipped message="x"/></testcase>
<testcase classname="tests.e2e.doc.test_api" name="test_c"/>
</testsuite></testsuites>"""


def load(tmp: Path, name: str, xml: str) -> dict[str, e2e_table.Outcome]:
    (tmp / name).mkdir()
    (tmp / name / "junit.xml").write_text(xml, encoding="utf-8")
    return e2e_table.load(tmp / name)


def test_same_table_passes(tmp_path: Path) -> None:
    text, mapping, same = native_parity.render(load(tmp_path, "p", PY), load(tmp_path, "n", NATIVE))
    assert same
    assert "Tests mapped one to one: 3 of 3" in text
    assert "test_skipped_module" in text
    assert "test_api.py::test_b[x-y]\tskipped\tskipped" in mapping


def test_a_difference_is_reported(tmp_path: Path) -> None:
    bad = NATIVE.replace('<testcase classname="tests.e2e.doc.test_api" name="test_c"/>', '<testcase classname="tests.e2e.doc.test_api" name="test_c"><failure message="boom"/></testcase>')
    text, _, same = native_parity.render(load(tmp_path, "p", PY), load(tmp_path, "n", bad))
    assert not same
    assert "test_c | passed | failed | boom" in text


def test_a_side_with_no_tests_is_not_a_match(tmp_path: Path) -> None:
    empty = load(tmp_path, "p", "<testsuites><testsuite/></testsuites>")
    assert native_parity.enough(empty, empty, 1) != ""
    assert "pytest side has 0" in native_parity.enough(empty, load(tmp_path, "n", NATIVE), 1)
    assert "native side has 0" in native_parity.enough(load(tmp_path, "q", PY), empty, 1)
    assert native_parity.enough(load(tmp_path, "r", PY), load(tmp_path, "s", NATIVE), 1) == ""


def test_an_unparseable_junit_file_is_an_error_not_a_file_to_skip(tmp_path: Path) -> None:
    (tmp_path / "bad").mkdir()
    (tmp_path / "bad" / "junit.xml").write_text("<testsuites><testsuite><testcase", encoding="utf-8")
    with pytest.raises(e2e_table.JunitError):
        e2e_table.load(tmp_path / "bad")


def test_the_command_fails_on_nothing_to_compare_and_on_a_truncated_file(tmp_path: Path) -> None:
    for d in ("p", "n"):
        (tmp_path / d).mkdir()
    (tmp_path / "p" / "j.xml").write_text("<testsuites><testsuite/></testsuites>", encoding="utf-8")
    (tmp_path / "n" / "j.xml").write_text("<testsuites><testsuite/></testsuites>", encoding="utf-8")
    run = [sys.executable, str(Path(native_parity.__file__)), "--pytest", str(tmp_path / "p"), "--native", str(tmp_path / "n")]
    assert subprocess.run(run, capture_output=True, text=True).returncode == 1, "0 of 0 is not a match"
    (tmp_path / "n" / "j.xml").write_text(NATIVE, encoding="utf-8")
    (tmp_path / "p" / "j.xml").write_text(PY, encoding="utf-8")
    assert subprocess.run(run, capture_output=True, text=True).returncode == 0
    (tmp_path / "p" / "j.xml").write_text(PY[:60], encoding="utf-8")
    assert subprocess.run(run, capture_output=True, text=True).returncode == 1, "a truncated junit file"


def test_a_failure_is_not_overwritten_by_a_later_pass_with_the_same_id(tmp_path: Path) -> None:
    (tmp_path / "g").mkdir()
    one = '<testsuites><testsuite><testcase classname="tests.e2e.doc.test_api" name="test_a"><failure message="boom"/></testcase></testsuite></testsuites>'
    two = '<testsuites><testsuite><testcase classname="tests.e2e.doc.test_api" name="test_a"/></testsuite></testsuites>'
    (tmp_path / "g" / "1.xml").write_text(one, encoding="utf-8")
    (tmp_path / "g" / "2.xml").write_text(two, encoding="utf-8")
    assert e2e_table.load(tmp_path / "g")["test_api.py::test_a"].status == "failed"
