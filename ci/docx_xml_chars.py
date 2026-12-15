"""A Word file must open: no character XML 1.0 does not allow in any XML part, for any book and language, against a running stack.

    python ci/docx_xml_chars.py --api http://localhost:5005 --files http://localhost:8089 --out DIR [--cases hi+ru:luk,hi+ru:mat,ru:luk,hi:luk,en:luk]

Why: a Hindi + Russian Luke document with every resource and the Translation Words of the words used could not be opened in Word ("illegal XML character, line 1, column 261802 of
/word/document.xml") while the same request for Matthew opened (data/doc-rs-docx-illegal-xml-char/report.md). Word is strict about XML 1.0's `Char`: #x9, #xA, #xD, #x20-#xD7FF, #xE000-#xFFFD,
#x10000-#x10FFFF. This asks the platform for the same request (each language of a case with every resource type the catalogue offers it for the book, `tw_mode` include_used, the Word
file), and reads every XML part of the file (`docx_check.illegal_xml_chars`); for each character found it says the code point, the part, the line and column, and which of the writer's
inputs (the dumped job's parts, `DOC_JOBD_DUMP_PARTS`) holds that character, so the source is named. A case a language does not offer anything for is said and skipped, never counted as passed.
Exit 1 on any illegal character, on a request that failed, or when nothing was checked. mypy --strict clean, no typing.Any.
"""

from __future__ import annotations

import argparse
import json
import sys
import urllib.error
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import docx_check  # noqa: E402
import docx_real  # noqa: E402

DEFAULT_CASES = "hi+ru:luk,hi+ru:luk:blo,hi+ru:mat,ru:luk,hi:luk,en:luk,es-419:luk"


def request_body(types_by_lang: dict[str, list[str]], book: str, strategy: str = "lbo") -> dict[str, docx_real.JsonValue]:
    requests: list[docx_real.JsonValue] = [{"lang_code": lang, "resource_type": t, "book_code": book} for lang, types in types_by_lang.items() for t in types]
    return {"email_address": None, "assembly_strategy_kind": strategy, "assembly_layout_kind": "1c", "generate_pdf": False, "generate_epub": False, "generate_docx": True,
            "resource_requests": requests, "tw_mode": "include_used"}


def removal_findings(files: str, key: str) -> list[dict[str, docx_real.JsonValue]]:
    """The findings of the document that say a character was left out of a source file (`xml_character_removed`)."""
    try:
        raw = json.loads(docx_real.http(f"{files}/{key}.findings.json", timeout=60))
    except (OSError, ValueError):
        return []
    items = raw if isinstance(raw, list) else raw.get("findings", []) if isinstance(raw, dict) else []
    return [f for f in items if isinstance(f, dict) and f.get("code") == "xml_character_removed"]


def sources_of(job_path: Path, chars: set[str]) -> list[str]:
    """Where in the writer's input each of the characters is: the part number, the path inside the part's text and the text around it."""
    if not job_path.is_file():
        return ["(no job kept beside the docx: the worker has no DOC_JOBD_DUMP_PARTS)"]
    job = json.loads(job_path.read_text(encoding="utf-8"))
    said: list[str] = []
    for i, part in enumerate(job.get("parts", [])):
        content = str(part.get("content", ""))
        for ch in sorted(chars):
            at = content.find(ch)
            n = content.count(ch)
            if at >= 0:
                said.append(f"part {i} (book_name {part.get('book_name')!r}): U+{ord(ch):04X} x{n}, first at {at}: ...{content[max(0, at - 80):at]!r} <here> {content[at + 1:at + 60]!r}...")
    for key in ("book_name", "title1", "title2"):
        for ch in sorted(chars):
            if ch in str(job.get(key, "")):
                said.append(f"job {key}: U+{ord(ch):04X}")
    return said or ["(the character is not in the writer's input: the writer made it)"]


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    ap.add_argument("--api", default="http://localhost:5005")
    ap.add_argument("--files", default="http://localhost:8089")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--cases", default=DEFAULT_CASES, help="LANG[+LANG]:BOOK[:STRATEGY] (lbo, blo), comma separated")
    a = ap.parse_args(argv)
    out: Path = a.out
    out.mkdir(parents=True, exist_ok=True)
    lines = ["| case | resources | Word file | XML characters |", "|---|---|---|---|"]
    failures = checked = 0
    for case in [c for c in a.cases.split(",") if c]:
        langs_s, book, *rest = case.split(":")
        strategy = rest[0] if rest else "lbo"
        langs = langs_s.split("+")
        stem = f"{'-'.join(langs)}-{book}" + (f"-{strategy}" if rest else "")
        try:
            types_by_lang = {lang: docx_real.resource_types(a.api, lang, book) for lang in langs}
            types_by_lang = {k: v for k, v in types_by_lang.items() if v}
            if not types_by_lang:
                lines.append(f"| {case} | none offered | not built | SKIPPED (nothing offered for any language) |")
                print(lines[-1], flush=True)
                continue
            key = docx_real.request_docx(a.api, a.files, request_body(types_by_lang, book, strategy), ("docx",), out, stem)
            job_path = out / f"{stem}.docx-job.json"
            try:
                job_path.write_bytes(docx_real.http(f"{a.files}/{key}.docx-job.json", timeout=300))
            except OSError as e:
                print(f"  (no docx job kept for {stem}: {e})", flush=True)
            told = removal_findings(a.files, key)
            (out / f"{stem}.findings-xml-chars.json").write_text(json.dumps(told, ensure_ascii=False, indent=1), encoding="utf-8")
            for f in told:
                print(f"    finding xml_character_removed: {str(f.get('message', ''))[:400]}", flush=True)
        except (SystemExit, OSError, urllib.error.URLError, ValueError) as e:
            failures += 1
            checked += 1
            lines.append(f"| {case} | - | not built | FAIL: {type(e).__name__}: {e} |"[:400])
            print(lines[-1], flush=True)
            continue
        checked += 1
        parts = docx_check.read_parts(out / f"{stem}.docx")
        problems = docx_check.illegal_xml_chars(parts)
        size = len(parts.get("word/document.xml", b""))
        resources = "; ".join(f"{k}: {','.join(v)}" for k, v in types_by_lang.items())
        lines.append(f"| {case} | {resources} | document.xml {size} bytes | {'PASS' if not problems else 'FAIL: ' + str(len(problems)) + ' problem(s)'} |")
        print(lines[-1], flush=True)
        if problems:
            failures += 1
            chars = docx_check.illegal_xml_char_set(parts)
            for pr in problems:
                print("   ", pr[:700], flush=True)
            for src in sources_of(job_path, chars):
                print("    source:", src[:700], flush=True)
    (out / "summary.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    if not checked:
        print("nothing was checked")
        return 1
    print(f"{checked} cases, {failures} failed")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
