"""Tests of `ci/approve_labels.py` (moving reviewed drafts to approved text) on a fixture catalog in a temporary directory, and its checks on the committed catalog.
mypy --strict clean, no typing.Any."""

from __future__ import annotations

import csv
import hashlib
import json
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent.parent / "ci"))
import approve_labels as a  # noqa: E402

HEADS = ["message id", "where it appears", "English source", "machine draft", "notes for reviewer", "approve?"]
REAL = a.CATALOG


def h(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()[:8]


def put(path: Path, data: dict[str, str] | dict[str, dict[str, str]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


EN_LABEL = {
    "common_bridge_note": "Text of the bridge {label}.",
    "doc_chapter_label": "Chapter {number}",
    "doc_pages": "{count, plural, one {# page} other {# pages in {book}}}",
    "doc_resource_name_ayt": "AYT",
    "doc_resource_name_cuv": "新标点和合本",
    "doc_title": "Title",
    "passages_title": "Passages",
    "stet_header": "Spiritual Terms Evaluation Tool (STET)",
}
EN_COMMON = {"common_hello": "Hello {name}", "common_language_name": "English", "common_language_english_name": "English"}
EN_DOC = {"doc_greeting": "Welcome", "doc_note": "Say it's {x}"}

DRAFT_LABEL_QQ = {
    "common_bridge_note": "Texto del puente {label}.",
    "doc_chapter_label": "Capítulo {number}",
    "doc_pages": "{count, plural, one {# página} other {# páginas en {book}}}",
    "doc_title": "Título",
    "passages_title": "Pasajes",
}
DRAFT_LABEL_QR = {"common_bridge_note": "Pont {label}.", "doc_chapter_label": "Chapitre {number}", "doc_title": "Titre", "passages_title": "Passages-fr"}
DRAFT_COMMON = {"common_hello": "Hola {name}", "common_language_name": "Español", "common_language_english_name": "Spanish"}
DRAFT_DOC = {"doc_greeting": "Bienvenido", "doc_note": "Dilo {x}"}


def drafts_states(en: dict[str, str], draft: dict[str, str]) -> dict[str, dict[str, str]]:
    return {i: {"en": h(en[i]), "state": "draft"} for i in sorted(draft)}


def make_tree(root: Path) -> Path:
    cat = root / "catalog"
    put(cat / "en.json", EN_LABEL)
    put(cat / "web" / "common" / "en.json", EN_COMMON)
    put(cat / "web" / "doc" / "en.json", EN_DOC)
    # qq: approved STET header, label drafts, web drafts in two areas
    put(cat / "qq.json", {"stet_header": "Herramienta (STET)"})
    put(cat / "qq.states.json", {"stet_header": {"state": "approved", "en": h(EN_LABEL["stet_header"])}})
    for lang, label in (("qq", DRAFT_LABEL_QQ), ("qr", DRAFT_LABEL_QR)):
        put(cat / "draft" / f"{lang}.json", dict(sorted(label.items())))
        put(cat / "draft" / f"{lang}.states.json", drafts_states(EN_LABEL, label))
        put(cat / "web" / "common" / "draft" / f"{lang}.json", dict(sorted(DRAFT_COMMON.items())))
        put(cat / "web" / "common" / "draft" / f"{lang}.states.json", drafts_states(EN_COMMON, DRAFT_COMMON))
        put(cat / "web" / "doc" / "draft" / f"{lang}.json", dict(sorted(DRAFT_DOC.items())))
        put(cat / "web" / "doc" / "draft" / f"{lang}.states.json", drafts_states(EN_DOC, DRAFT_DOC))
    return cat


def snapshot(cat: Path) -> dict[str, bytes]:
    return {str(p.relative_to(cat)): p.read_bytes() for p in sorted(cat.rglob("*")) if p.is_file()}


def sheet(path: Path, rows: list[dict[str, str]], corrected: bool = False, bom: bool = True) -> Path:
    heads = HEADS + (["corrected text"] if corrected else [])
    with path.open("w", encoding="utf-8-sig" if bom else "utf-8", newline="") as f:
        w = csv.writer(f)
        w.writerow(heads)
        for r in rows:
            w.writerow([r.get(k, "") for k in heads])
    return path


def row(id_: str, answer: str = "yes", english: str | None = None, draft: str | None = None, corrected: str = "", notes: str = "") -> dict[str, str]:
    kind_en = {**EN_LABEL, **EN_COMMON, **EN_DOC}
    return {
        "message id": id_,
        "where it appears": "somewhere",
        "English source": kind_en.get(id_, "") if english is None else english,
        "machine draft": {**DRAFT_LABEL_QQ, **DRAFT_COMMON, **DRAFT_DOC}.get(id_, "") if draft is None else draft,
        "notes for reviewer": notes,
        "approve?": answer,
        "corrected text": corrected,
    }


def run(cat: Path, sheet_path: Path, *extra: str, lang: str = "qq") -> int:
    return a.main([str(sheet_path), "--lang", lang, "--catalog", str(cat), *extra])


def read(cat: Path, rel: str) -> dict[str, str]:
    return a.read_flat(cat / rel)


def states(cat: Path, rel: str) -> dict[str, dict[str, str]]:
    return a.read_states(cat / rel)


# ---- the ICU reader


def test_placeholders_of_plain_plural_select_and_quoted_text() -> None:
    assert a.placeholders("Chapter {number}") == {"number"}
    assert a.placeholders("{count, plural, one {# page} other {# pages in {book}}}") == {"count", "book"}
    assert a.placeholders("{g, select, male {He {name}} other {They}}") == {"g", "name"}
    assert a.placeholders("It''s '{not}' a name") == frozenset()
    assert a.placeholders("{n, number}") == {"n"}
    assert a.placeholders("plain") == frozenset()


@pytest.mark.parametrize("bad", ["Chapter {number", "Chapter number}", "{count, plural, one {# page}}", "{}", "{a b}", "{n, plural, other {x}", "{n, plural}"])
def test_unbalanced_or_broken_messages_are_errors(bad: str) -> None:
    with pytest.raises(a.IcuError):
        a.placeholders(bad)


def test_every_committed_english_message_and_draft_parses_and_matches_its_english_placeholders() -> None:
    tree = a.Tree(REAL)
    for kind in tree.kinds():
        for i, text in tree.english(kind).items():
            a.placeholders(text)
    for lang in tree.languages():
        for kind in tree.kinds():
            d = tree.draft(lang, kind)
            for i, text in d.messages.items():
                assert a.placeholders(text) == a.placeholders(tree.english(kind)[i]), f"{lang} {kind} {i}"


# ---- dry run, apply, corrected text


def test_dry_run_is_the_default_prints_what_would_change_and_writes_nothing(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    cat = make_tree(tmp_path)
    before = snapshot(cat)
    s = sheet(tmp_path / "qq.csv", [row("common_bridge_note"), row("doc_chapter_label"), row("doc_title", "no"), row("passages_title", "")])
    assert run(cat, s) == 0
    out = capsys.readouterr().out
    assert "dry run" in out and "APPROVE label common_bridge_note" in out and "APPROVE label doc_chapter_label" in out
    assert "approved (yes): 2; left as draft: 2" in out
    assert "counts: 2 label message(s) and 0 web message(s)" in out
    assert "+++ b/catalog/qq.json" in out and "--- a/catalog/draft/qq.json" in out
    assert snapshot(cat) == before


def test_apply_moves_the_messages_with_the_hash_of_the_english(tmp_path: Path) -> None:
    cat = make_tree(tmp_path)
    s = sheet(tmp_path / "qq.csv", [row("common_bridge_note"), row("doc_chapter_label"), row("doc_title", "no")])
    assert run(cat, s, "--apply") == 0
    approved = read(cat, "qq.json")
    assert approved == {"stet_header": "Herramienta (STET)", "common_bridge_note": "Texto del puente {label}.", "doc_chapter_label": "Capítulo {number}"}
    st = states(cat, "qq.states.json")
    assert st["common_bridge_note"] == {"state": "approved", "en": h(EN_LABEL["common_bridge_note"])}
    assert st["stet_header"]["state"] == "approved"
    draft = read(cat, "draft/qq.json")
    assert "common_bridge_note" not in draft and "doc_chapter_label" not in draft and "doc_title" in draft
    assert set(states(cat, "draft/qq.states.json")) == set(draft)
    # the draft states are still what gen_label_states would write: the English hash and `draft`
    assert states(cat, "draft/qq.states.json") == drafts_states(EN_LABEL, draft)
    assert (cat / "draft" / "qq.json").read_text(encoding="utf-8").endswith("}\n")
    # the other language and the web files are untouched
    assert read(cat, "draft/qr.json") == dict(sorted(DRAFT_LABEL_QR.items()))


def test_a_corrected_text_becomes_the_approved_text_and_the_notes_never_reach_a_file(tmp_path: Path) -> None:
    cat = make_tree(tmp_path)
    s = sheet(
        tmp_path / "qq.csv",
        [row("doc_chapter_label", corrected="Cap. {number}", notes="Reviewer: Jane Q. Reviewer, 2026-12-20, better word"), row("doc_title", notes="Checked by J. Reviewer 2026-12-21")],
        corrected=True,
    )
    assert run(cat, s, "--apply") == 0
    approved = read(cat, "qq.json")
    assert approved["doc_chapter_label"] == "Cap. {number}" and approved["doc_title"] == "Título"
    for p in cat.rglob("*"):
        if p.is_file():
            text = p.read_text(encoding="utf-8")
            assert "Reviewer" not in text and "2026-12-2" not in text and "Jane" not in text, p


def test_the_dry_run_shows_the_draft_and_the_correction(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    cat = make_tree(tmp_path)
    s = sheet(tmp_path / "qq.csv", [row("doc_chapter_label", corrected="Cap. {number}")], corrected=True)
    assert run(cat, s) == 0
    out = capsys.readouterr().out
    assert "[corrected text]" in out and "draft   : Capítulo {number}" in out and "approved: Cap. {number}" in out and "1 of them with the reviewer's corrected text" in out


# The notes cell of the file the review mode writes (frontend-kit/src/review/sheet.ts, `reviewerNote`): the note about curly brackets when the English has a piece in curly brackets,
# then "Where it appears: <the specific place>", then "What it is: <the description>" for the entries that have one, separated by " | ". It has quotes, colons, a comma and a
# pipe, and is long: the script must read the sheet the same with it as with an empty cell.
BROWSER_NOTES = {
    "doc_title": "Where it appears: Title page: the line that names the language, the resources and the books.",
    "doc_chapter_label": 'Keep every piece in curly brackets exactly as it is. | Where it appears: Chapter heading in the body of the Word file and the PDF.',
    "passages_title": "Where it appears: Title of the Passages document.",
    "common_bridge_note": "Keep every piece in curly brackets exactly as it is. | Where it appears: Passages and STET tables: the note added to a verse that is printed together with others (a bridge).",
    "common_language_name": "Where it appears: Passages, step 1 Language: the name of the language, \"as written\", in the list. | What it is: The language's name written in that language.",
}


def test_the_notes_the_review_mode_writes_change_nothing_for_the_script(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    # one sheet with empty notes cells, one with the notes of the browser's file, the same answers: the same plan, the same files after --apply
    answers = [("doc_title", "yes", ""), ("doc_chapter_label", "yes", "Cap. {number}"), ("passages_title", "no", ""), ("common_bridge_note", "", ""), ("common_language_name", "YES", "")]
    outputs: dict[str, str] = {}
    snapshots: dict[str, dict[str, bytes]] = {}
    for name, notes in (("plain", {}), ("browser", BROWSER_NOTES)):
        cat = make_tree(tmp_path / name)
        s = sheet(tmp_path / name / "qq.csv", [row(i, ans, corrected=c, notes=notes.get(i, "")) for i, ans, c in answers], corrected=True)
        rows, problems = a.read_sheet(s)
        assert problems == [] and [r.notes for r in rows] == [notes.get(i, "") for i, _, _ in answers]
        assert run(cat, s) == 0
        outputs[name] = capsys.readouterr().out.replace(str(s), "SHEET")
        assert run(cat, s, "--apply") == 0
        capsys.readouterr()
        snapshots[name] = {k: v for k, v in snapshot(cat).items()}
    assert outputs["browser"] == outputs["plain"]
    assert "answered `no` with a better wording" not in outputs["browser"]
    assert snapshots["browser"] == snapshots["plain"]
    approved = a.read_flat(tmp_path / "browser" / "catalog" / "qq.json")
    assert approved["doc_title"] == "Título" and approved["doc_chapter_label"] == "Cap. {number}" and "passages_title" not in approved
    # the notes never reach a catalog file
    for p in (tmp_path / "browser" / "catalog").rglob("*"):
        if p.is_file():
            assert "Where it appears" not in p.read_text(encoding="utf-8"), p
    # and the one thing the script reads in this column is still read: a `no` whose note starts with "Better:" is listed
    s2 = sheet(tmp_path / "browser" / "qq2.csv", [row("doc_title", "no", notes="Better: Titulo mejor | " + BROWSER_NOTES["doc_title"])])
    assert run(make_tree(tmp_path / "third"), s2) == 0
    assert "answered `no` with a better wording" in capsys.readouterr().out


def test_a_sheet_made_before_the_corrected_text_column_still_reads(tmp_path: Path) -> None:
    cat = make_tree(tmp_path)
    s = sheet(tmp_path / "qq.csv", [row("doc_title")], corrected=False)
    assert run(cat, s, "--apply") == 0
    assert read(cat, "qq.json")["doc_title"] == "Título"


def test_no_with_a_better_wording_is_listed_and_left_a_draft(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    cat = make_tree(tmp_path)
    before = snapshot(cat)
    s = sheet(tmp_path / "qq.csv", [row("doc_title", "no", notes="Better: Titulo mejor"), row("doc_chapter_label", "maybe")])
    assert run(cat, s, "--apply") == 0
    out = capsys.readouterr().out
    assert "answered `no` with a better wording" in out and "doc_title" in out and "not understood" in out
    assert snapshot(cat) == before


def test_columns_are_found_by_heading_in_any_order(tmp_path: Path) -> None:
    cat = make_tree(tmp_path)
    p = tmp_path / "qq.csv"
    p.write_text("approve?,message id,corrected text\nYES ,doc_title,\n", encoding="utf-8")
    assert run(cat, p, "--apply") == 0
    assert read(cat, "qq.json")["doc_title"] == "Título"


# ---- the web messages


def test_web_messages_go_to_their_area_and_the_empty_drafts_of_a_language_are_deleted_with_the_last(tmp_path: Path) -> None:
    cat = make_tree(tmp_path)
    s = sheet(tmp_path / "web.csv", [row("common_language_name"), row("common_language_english_name"), row("doc_greeting")])
    assert run(cat, s, "--apply") == 0
    assert read(cat, "web/common/qq.json") == {"common_language_name": "Español", "common_language_english_name": "Spanish"}
    assert states(cat, "web/common/qq.states.json")["common_language_name"] == {"state": "approved", "en": h("English")}
    assert read(cat, "web/doc/qq.json") == {"doc_greeting": "Bienvenido"}
    assert read(cat, "web/common/draft/qq.json") == {"common_hello": "Hola {name}"}
    assert read(cat, "web/doc/draft/qq.json") == {"doc_note": "Dilo {x}"}
    s2 = sheet(tmp_path / "web2.csv", [row("common_hello"), row("doc_note")])
    assert run(cat, s2, "--apply") == 0
    # every area's draft is now empty: the language's web drafts are removed in all areas, so the build does not see a half-drafted language
    for area in ("common", "doc"):
        assert not (cat / "web" / area / "draft" / "qq.json").exists() and not (cat / "web" / area / "draft" / "qq.states.json").exists()
        assert (cat / "web" / area / "draft" / "qr.json").exists()


def test_a_label_and_a_web_message_in_one_sheet(tmp_path: Path) -> None:
    cat = make_tree(tmp_path)
    s = sheet(tmp_path / "qq.csv", [row("doc_title"), row("common_hello")])
    assert run(cat, s, "--apply") == 0
    assert read(cat, "qq.json")["doc_title"] == "Título" and read(cat, "web/common/qq.json") == {"common_hello": "Hola {name}"}


# ---- a language with no approved catalog yet


def test_a_language_with_no_approved_catalog_gets_one(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    cat = make_tree(tmp_path)
    assert not (cat / "qr.json").exists()
    s = sheet(tmp_path / "qr.csv", [row("common_bridge_note", draft=DRAFT_LABEL_QR["common_bridge_note"]), row("passages_title", draft="Passages-fr")])
    assert run(cat, s, lang="qr") == 0
    out = capsys.readouterr().out
    assert "create catalog/qr.json" in out and "create catalog/qr.states.json" in out and "new approved catalog for qr" in out and "registration: none to edit" in out
    assert not (cat / "qr.json").exists()
    assert run(cat, s, "--apply", lang="qr") == 0
    assert read(cat, "qr.json") == {"common_bridge_note": "Pont {label}.", "passages_title": "Passages-fr"}
    assert states(cat, "qr.states.json")["passages_title"] == {"state": "approved", "en": h("Passages")}
    assert set(read(cat, "draft/qr.json")) == {"doc_chapter_label", "doc_title"}


def test_the_file_name_gives_the_language_when_lang_is_not_given(tmp_path: Path) -> None:
    cat = make_tree(tmp_path)
    s = sheet(tmp_path / "qr.csv", [row("doc_title", draft="Titre")])
    assert a.main([str(s), "--catalog", str(cat), "--apply"]) == 0
    assert read(cat, "qr.json") == {"doc_title": "Titre"}


# ---- idempotence


def test_a_second_apply_changes_nothing(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    cat = make_tree(tmp_path)
    s = sheet(tmp_path / "qq.csv", [row("common_bridge_note"), row("doc_chapter_label", corrected="Cap. {number}")], corrected=True)
    assert run(cat, s, "--apply") == 0
    after = snapshot(cat)
    capsys.readouterr()
    assert run(cat, s, "--apply") == 0
    out = capsys.readouterr().out
    assert "already approved with this text, no change" in out and "files:\n    (none: nothing to change)" in out
    assert snapshot(cat) == after


def test_an_id_already_approved_with_other_text_is_refused(tmp_path: Path) -> None:
    cat = make_tree(tmp_path)
    s = sheet(tmp_path / "qq.csv", [row("doc_chapter_label")], corrected=True)
    assert run(cat, s, "--apply") == 0
    after = snapshot(cat)
    s2 = sheet(tmp_path / "again.csv", [row("doc_chapter_label", corrected="Otro {number}")], corrected=True)
    assert run(cat, s2, "--apply") == a.REFUSED
    assert snapshot(cat) == after


# ---- every refusal changes nothing


GOOD = row("doc_title")


def refused(tmp_path: Path, rows: list[dict[str, str]], capsys: pytest.CaptureFixture[str], lang: str = "qq", corrected: bool = True, cat_edit: dict[str, str] | None = None) -> str:
    cat = make_tree(tmp_path)
    if cat_edit:
        # a stale draft: the English of one message changed after the draft was made
        put(cat / "en.json", {**EN_LABEL, **cat_edit})
    before = snapshot(cat)
    s = sheet(tmp_path / "sheet.csv", rows, corrected=corrected)
    for extra in ((), ("--apply",)):
        capsys.readouterr()
        assert run(cat, s, *extra, lang=lang) == a.REFUSED
        out = capsys.readouterr().out
        assert out.startswith("REFUSED: nothing was changed")
        assert snapshot(cat) == before, "a refusal changes nothing, a good row of the same sheet included"
    return out


def test_refuses_a_missing_placeholder(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    out = refused(tmp_path, [GOOD, row("doc_chapter_label", corrected="Capítulo")], capsys)
    assert "missing {number}" in out and "placeholders are not the English ones" in out


def test_refuses_a_placeholder_the_english_does_not_have(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    out = refused(tmp_path, [row("doc_chapter_label", corrected="Capítulo {number} {extra}")], capsys)
    assert "not in the English: {extra}" in out


def test_refuses_a_changed_plural_or_select_variable(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    out = refused(tmp_path, [row("doc_pages", corrected="{n, plural, one {# página} other {# páginas en {book}}}")], capsys)
    assert "missing {count}" in out and "{n}" in out
    out = refused(tmp_path / "b", [row("doc_pages", corrected="{count, plural, one {# página} other {# páginas}}")], capsys)
    assert "missing {book}" in out


def test_refuses_an_id_that_is_not_in_the_languages_drafts(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert "already approved in qq with other text" in refused(tmp_path, [row("stet_header")], capsys)
    assert "not a message of the platform" in refused(tmp_path / "b", [row("no_such_id")], capsys)
    cat = tmp_path / "c"
    cat.mkdir()
    # an id of the English that this language has no draft of
    base = make_tree(cat)
    drafts = read(base, "draft/qq.json")
    del drafts["doc_title"]
    put(base / "draft" / "qq.json", drafts)
    put(base / "draft" / "qq.states.json", drafts_states(EN_LABEL, drafts))
    s = sheet(cat / "s.csv", [row("doc_title")])
    before = snapshot(base)
    assert run(base, s) == a.REFUSED and snapshot(base) == before
    assert "not in the drafts of qq" in capsys.readouterr().out


def test_refuses_a_stale_english_hash(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    out = refused(tmp_path, [row("doc_chapter_label", english="Chapter {number}")], capsys, cat_edit={"doc_chapter_label": "Chapter number {number}"})
    assert "stale" in out and "doc_chapter_label" in out


def test_refuses_a_sheet_made_from_other_english_or_another_draft(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert "sheet's English source is not the English now" in refused(tmp_path, [row("doc_title", english="Another title")], capsys)
    assert "sheet's machine draft is not the draft in the catalog" in refused(tmp_path / "b", [row("doc_title", draft="Otro título")], capsys)


def answered_for(english: str, draft: str) -> str:
    """The end of the notes cell of a row the review mode answered (frontend-kit/src/review/sheet.ts, `NOTE_ANSWERED_FOR`): the hashes of the text the reviewer saw."""
    return f"Where it appears: somewhere. | Answered for: English {h(english)}, draft {h(draft)}"


def test_refuses_a_row_answered_for_other_english_or_another_draft_than_the_catalog_has_now(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    # the file of the review mode: its cells are the catalog's own text now, and its answer says which text the reviewer saw. A reviewer who saw another draft did not see this one.
    seen_draft = answered_for(EN_LABEL["doc_title"], "Otro título")
    out = refused(tmp_path, [GOOD | {"notes for reviewer": seen_draft}], capsys)
    assert "doc_title" in out and "the answer was given for other text" in out and h("Otro título") in out and h("Título") in out
    # the same for a corrected text: the wording was written for another draft
    out = refused(tmp_path / "b", [row("doc_chapter_label", corrected="Cap. {number}", notes=answered_for(EN_LABEL["doc_chapter_label"], "Capitulo viejo {number}"))], capsys)
    assert "the answer was given for other text" in out
    # and for other English
    out = refused(tmp_path / "c", [row("doc_title", notes=answered_for("Heading", "Título"))], capsys)
    assert "the answer was given for other text" in out and h("Heading") in out
    # a draft that differs only by a space at its end is another text too (the hash is of the exact text)
    out = refused(tmp_path / "d", [row("doc_title", notes=answered_for(EN_LABEL["doc_title"], "Título "))], capsys)
    assert "the answer was given for other text" in out


def test_a_row_answered_for_the_text_the_catalog_has_is_approved_and_a_row_without_the_hashes_reads_as_before(tmp_path: Path) -> None:
    cat = make_tree(tmp_path)
    rows = [
        row("doc_title", notes=answered_for(EN_LABEL["doc_title"], DRAFT_LABEL_QQ["doc_title"])),
        row("doc_chapter_label", corrected="Cap. {number}", notes="Keep every piece in curly brackets exactly as it is. | " + answered_for(EN_LABEL["doc_chapter_label"], DRAFT_LABEL_QQ["doc_chapter_label"])),
        row("passages_title", notes="Where it appears: Title of the Passages document."),
        # a row that is not approved is not checked: its hashes say nothing about an approval
        row("common_bridge_note", "", notes=answered_for("other", "other")),
    ]
    assert run(cat, sheet(tmp_path / "qq.csv", rows, corrected=True), "--apply") == 0
    approved = read(cat, "qq.json")
    assert approved["doc_title"] == "Título" and approved["doc_chapter_label"] == "Cap. {number}" and approved["passages_title"] == "Pasajes" and "common_bridge_note" not in approved
    # the hashes of the notes cell do not reach a catalog file
    for p in cat.rglob("*"):
        if p.is_file():
            assert "Answered for" not in p.read_text(encoding="utf-8"), p


def test_refuses_unbalanced_braces_and_a_syntax_error(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert "an opening brace `{` is not closed" in refused(tmp_path, [row("doc_chapter_label", corrected="Capítulo {number")], capsys)
    assert "closing brace" in refused(tmp_path / "b", [row("doc_chapter_label", corrected="Capítulo {number}}")], capsys)
    assert "no `other` branch" in refused(tmp_path / "c", [row("doc_pages", corrected="{count, plural, one {# página}}")], capsys)


def test_refuses_the_seven_bible_version_names(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    for code in a.BIBLE_CODES:
        # their ids, even in a sheet that says yes (no draft of them exists, and none may be approved)
        out = refused(tmp_path / code, [row(f"doc_resource_name_{code}")], capsys)
        assert "seven Bible version names" in out
    # a text that carries one of the names, as the code or as the title
    assert "names the Bible version `ayt`" in refused(tmp_path / "t1", [row("doc_title", corrected="Biblia AYT")], capsys)
    assert "新标点和合本" in refused(tmp_path / "t2", [row("doc_title", corrected="Versión 新标点和合本")], capsys)
    # a word that only contains a code is not one
    cat = make_tree(tmp_path / "ok")
    assert run(cat, sheet(tmp_path / "ok.csv", [row("doc_title", corrected="Navegación")], corrected=True), "--apply") == 0


def test_refuses_text_that_looks_like_a_bible_reference(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert "Bible reference" in refused(tmp_path, [row("doc_title", corrected="Juan 3:16 porque de tal manera")], capsys)


def test_refuses_a_language_it_does_not_know(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    out = refused(tmp_path, [GOOD], capsys, lang="zz")
    assert "language `zz` is not known" in out


def test_refuses_an_empty_corrected_text_that_is_only_spaces_is_no_correction_and_a_duplicate_row(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert "the id is in the sheet twice" in refused(tmp_path, [GOOD, GOOD], capsys)


# ---- a corrected text is taken exactly as it is written (PL-2 of the second review)


def separator_tree(root: Path) -> Path:
    """The fixture catalog with the list separator, the one label whose text is its space, drafted for qq."""
    cat = make_tree(root)
    en = {**EN_LABEL, "common_list_separator": ", "}
    draft = {**DRAFT_LABEL_QQ, "common_list_separator": ", "}
    put(cat / "en.json", en)
    put(cat / "draft" / "qq.json", dict(sorted(draft.items())))
    put(cat / "draft" / "qq.states.json", drafts_states(en, draft))
    return cat


def test_a_corrected_list_separator_keeps_its_space(tmp_path: Path) -> None:
    cat = separator_tree(tmp_path)
    s = sheet(tmp_path / "qq.csv", [row("common_list_separator", english=", ", draft=", ", corrected="; ")], corrected=True)
    assert run(cat, s, "--apply") == 0
    assert read(cat, "qq.json")["common_list_separator"] == "; "  # before the fix: ";"
    assert (cat / "qq.json").read_text(encoding="utf-8").count('"common_list_separator": "; "') == 1


def test_a_corrected_text_keeps_the_spaces_at_its_ends_for_every_message_and_the_dry_run_names_them(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    cat = separator_tree(tmp_path)
    rows = [
        row("common_list_separator", english=", ", draft=", ", corrected="\u061b "),
        row("doc_title", corrected=" Título nuevo  "),
        row("doc_chapter_label", corrected="Cap. {number}"),
        row("passages_title"),
    ]
    s = sheet(tmp_path / "qq.csv", rows, corrected=True)
    assert run(cat, s) == 0
    out = capsys.readouterr().out
    # the person who approves is told of a corrected text whose spaces at its ends are not those of the English: a space typed by accident is seen before --apply
    assert "warning: doc_title: the corrected text does not begin and end with the same white space as the English (English 'Title', corrected ' Título nuevo  '); it is approved exactly as written" in out
    # a separator that keeps the space of the English, a text with no space at its ends and a draft approved as it is are not named
    assert "warning: common_list_separator" not in out and "warning: doc_chapter_label" not in out and "warning: passages_title" not in out
    assert run(cat, s, "--apply") == 0
    approved = read(cat, "qq.json")
    assert approved["common_list_separator"] == "\u061b " and approved["doc_title"] == " Título nuevo  " and approved["doc_chapter_label"] == "Cap. {number}" and approved["passages_title"] == "Pasajes"
    # a second apply of the same sheet changes nothing (the text already approved is compared as before)
    after = snapshot(cat)
    assert run(cat, s, "--apply") == 0
    assert snapshot(cat) == after


def test_a_corrected_separator_without_the_space_of_the_english_is_approved_as_written_and_named_in_a_warning(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    # a spreadsheet, or a person, removed the space: the script does not guess one, it says what it sees
    cat = separator_tree(tmp_path)
    s = sheet(tmp_path / "qq.csv", [row("common_list_separator", english=", ", draft=", ", corrected=";")], corrected=True)
    assert run(cat, s, "--apply") == 0
    assert "warning: common_list_separator: the corrected text does not begin and end with the same white space as the English (English ', ', corrected ';')" in capsys.readouterr().out
    assert read(cat, "qq.json")["common_list_separator"] == ";"


def test_a_corrected_text_that_is_empty_or_only_white_space_is_no_correction_as_before(tmp_path: Path) -> None:
    for name, text in (("empty", ""), ("spaces", "   "), ("tab", "\t"), ("newline", " \n ")):
        cat = make_tree(tmp_path / name)
        s = sheet(tmp_path / name / "qq.csv", [row("doc_title", corrected=text)], corrected=True)
        assert run(cat, s, "--apply") == 0
        assert read(cat, "qq.json")["doc_title"] == "Título", name  # the draft as it is


def test_refuses_a_sheet_without_the_columns_or_not_utf8(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    cat = make_tree(tmp_path)
    before = snapshot(cat)
    p = tmp_path / "x.csv"
    p.write_text("a,b\n1,2\n", encoding="utf-8")
    assert run(cat, p, "--apply") == a.REFUSED
    p.write_bytes(b"message id,approve?\n\xff\xfe,yes\n")
    assert run(cat, p, "--apply") == a.REFUSED
    assert snapshot(cat) == before


def test_one_bad_row_stops_the_good_rows_too(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    out = refused(tmp_path, [row("doc_title"), row("passages_title"), row("doc_chapter_label", corrected="Capítulo")], capsys)
    assert out.count("  - ") == 1


def test_all_the_problems_are_listed_at_once(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    out = refused(tmp_path, [row("doc_chapter_label", corrected="Capítulo"), row("no_such_id"), row("doc_pages", corrected="{count, plural, one {x}}")], capsys)
    assert out.count("  - ") == 3


# ---- the status


def test_status_counts_approved_and_draft_and_says_what_approving_unlocks(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    cat = make_tree(tmp_path)
    assert a.main(["--status", "--catalog", str(cat)]) == 0
    out = capsys.readouterr().out
    assert "qq       Tier 1 (STET labels approved)" in out and "qr       Tier 2 (no approved STET labels)" in out
    assert "labels: 1 approved / 5 draft    web: 0 approved / 5 draft" in out
    assert "the 4 column notes: 0/4 approved" in out
    assert "approving the 4 remaining note(s) makes every note in a Passages or STET column of qq approved text" in out
    assert run(cat, sheet(tmp_path / "s.csv", [row("common_bridge_note"), row("passages_title")]), "--apply") == 0
    capsys.readouterr()
    assert a.main(["--status", "--catalog", str(cat)]) == 0
    out = capsys.readouterr().out
    assert "labels: 3 approved / 3 draft" in out and "label groups approved: DOC 0/" in out and "Passages 2/2" in out


def test_status_and_a_sheet_cannot_be_mixed(tmp_path: Path) -> None:
    cat = make_tree(tmp_path)
    with pytest.raises(SystemExit):
        a.main(["--status", str(tmp_path / "x.csv"), "--catalog", str(cat)])


# ---- the committed catalog


def test_the_status_runs_on_the_committed_catalog_and_a_dry_run_with_nothing_approved_writes_nothing(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert a.main(["--status"]) == 0
    out = capsys.readouterr().out
    assert "es-419" in out and "total over" in out
    # a sheet with every row `no` is a dry run with nothing to do, and `--apply` of it writes nothing either
    before = {p: p.read_bytes() for p in sorted(REAL.rglob("*.json"))}
    s = sheet(tmp_path / "es-419.csv", [{"message id": "common_bridge_note", "approve?": "no"}], corrected=True)
    assert a.main([str(s), "--apply"]) == 0
    assert {p: p.read_bytes() for p in sorted(REAL.rglob("*.json"))} == before


def test_the_generators_exit_zero_on_the_committed_catalog() -> None:
    root = Path(__file__).resolve().parent.parent.parent
    for script in ("gen_label_states.py", "gen_web_states.py"):
        done = subprocess.run([sys.executable, "-I", str(root / "ci" / script)], capture_output=True, text=True, check=False)
        assert done.returncode == 0, f"{script}: {done.stdout}{done.stderr}"
