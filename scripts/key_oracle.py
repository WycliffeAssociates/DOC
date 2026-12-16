"""Differential oracle for the document request key: DOC's own `backend/doc/utils/request_key.py` (imported by
path, stdlib only) plus a transcription of `document_request_key` / `select_assembly_layout_kind` from
`document_generator.py` (pydantic is not needed for hashing). The transcription is validated against the
three golden keys DOC pins (two in tests/unit/test_document_generator.py, one from the interleave oracle)
before it generates anything.

    python3 -I key_oracle.py DOC_ROOT OUT.json [N]
"""

from __future__ import annotations

import importlib.util
import json
import random
import sys
from collections.abc import Mapping
from pathlib import Path
from types import ModuleType

# The settings the platform hashes: each is a real field of this platform's request. The oracle hashes exactly these through DOC's own `request_key.py`.
DEFAULTS: dict[str, object] = {
    "assembly_layout_kind": "1c", "generate_docx": False,
    "use_chapter_labels": False, "use_prince": False,
    "show_tn_book_intro": True, "show_bc_book_intro": True, "show_tn_chapter_intro": True, "show_bc_chapter_commentary": True,
}
# Fields DOC's Python hashes and this platform does not hash. They are not in DEFAULTS, so they never reach the key; the generator still draws them (in the
# order of the earlier fixture, so the requests are the same ones) to prove that a request that carries one has the key of the same request without it.
# The two column settings are refused by the platform (the generator never sends them); `limit_words` is ignored (the generator sends it as `false`).
DRAWN: dict[str, object] = {
    "assembly_layout_kind": "1c", "generate_docx": False, "limit_words": None,
    "use_chapter_labels": False, "use_prince": False, "use_two_column_layout_for_tn_notes": False,
    "use_two_column_layout_for_tq_notes": False,
    "show_tn_book_intro": True, "show_bc_book_intro": True, "show_tn_chapter_intro": True, "show_bc_chapter_commentary": True,
}
REMOVED_OPTIONS = {"use_two_column_layout_for_tn_notes", "use_two_column_layout_for_tq_notes"}
IGNORED_FIELDS = {"limit_words"}
STRATEGIES = ["lbo", "blo", "lvo", "bvo", "stet"]
RESOURCE_TYPES = ["ulb", "udb", "reg", "tn", "tn-condensed", "tq", "tw", "bc", "cuv", "nav", "blv", "f10"]
BOOKS = ["gen", "exo", "mat", "mrk", "luk", "jhn", "act", "rom", "jud", "3jn", "tit", "phm", "rev", "1co", "psa", "isa"]
LANGS = ["en", "es-419", "fr", "sw", "pt-br", "hi", "km", "ur", "arb", "ru", "zh", "tpi", "ach-SS-acholi"]


def load(doc_root: Path) -> ModuleType:
    spec = importlib.util.spec_from_file_location("request_key", doc_root / "backend/doc/utils/request_key.py")
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    sys.modules["request_key"] = mod
    spec.loader.exec_module(mod)
    return mod


def resolve_layout(req: Mapping[str, object]) -> str:
    source = str(req.get("document_request_source", "test"))
    layout = req.get("assembly_layout_kind", "1c")
    strategy = req["assembly_strategy_kind"]
    if source == "test" and layout:
        return str(layout)
    if strategy == "stet":
        return "stet"
    return "1c"


def key_of(rk: ModuleType, req: Mapping[str, object], resolve: bool) -> str:
    """`resolve=False` is what the unit tests' golden calls do (document_request_key on a model that never went
    through initialize_document_request_and_key); `resolve=True` is the real path."""
    resources = req["resource_requests"]
    assert isinstance(resources, list)
    settings = {f: req.get(f, d) for f, d in DEFAULTS.items()}
    settings["assembly_strategy_kind"] = req["assembly_strategy_kind"]
    if resolve:
        settings["assembly_layout_kind"] = resolve_layout(req)
    elif "assembly_layout_kind" in req:
        settings["assembly_layout_kind"] = req["assembly_layout_kind"]
    slug = rk.resources_slug([r["lang_code"] for r in resources], [r["resource_type"] for r in resources], [r["book_code"] for r in resources])
    return str(rk.request_key(slug, {"resources": [[r["lang_code"], r["resource_type"], r["book_code"]] for r in resources], "settings": {k: settings[k] for k in sorted(settings)}}))


def rr(lang: str, rt: str, book: str) -> dict[str, str]:
    return {"lang_code": lang, "resource_type": rt, "book_code": book}


def check_properties(rk: ModuleType, base: dict[str, object]) -> None:
    """What the comparison proves besides the fixed keys: the same request gives the same key, every real setting (and the strategy, the resources) changes the key, and a
    field the platform does not have does not."""
    key = key_of(rk, base, resolve=True)
    assert key_of(rk, json.loads(json.dumps(base)), resolve=True) == key
    for field, default in DEFAULTS.items():
        if field == "assembly_layout_kind":
            flipped: object = "2c_sl_sr"
        else:
            flipped = not default
        assert key_of(rk, dict(base, **{field: flipped, "document_request_source": "test"}), resolve=True) != key_of(rk, dict(base, **{"document_request_source": "test"}), resolve=True), field
    assert key_of(rk, dict(base, assembly_strategy_kind="blo"), resolve=True) != key
    assert key_of(rk, dict(base, resource_requests=[rr("en", "ulb", "mat")]), resolve=True) != key
    for field in sorted(IGNORED_FIELDS):
        for value in (True, False, None, "x"):
            assert key_of(rk, dict(base, **{field: value}), resolve=True) == key, (field, value)
    for field in sorted(REMOVED_OPTIONS):
        for value in (True, False):
            assert key_of(rk, dict(base, **{field: value}), resolve=True) == key, (field, value)


def main(argv: list[str]) -> int:
    doc_root, out = Path(argv[0]), Path(argv[1])
    n = int(argv[2]) if len(argv) > 2 else 300
    rk = load(doc_root)
    # the three goldens. DOC's own goldens (en_ulb_mat_51e0ec31fcf6, en_ulb-tw_mat_3aedae0c17cc, en_ulb-tn_jud_1d0f1d2a5511) hash the three Python-only settings; the platform
    # does not, so its keys for the same requests are new ones: the hash of DOC's own `request_key.py` over the settings the platform has.
    g1 = {"assembly_strategy_kind": "lbo", "resource_requests": [rr("en", "ulb", "mat")]}
    assert key_of(rk, g1, resolve=False) == "en_ulb_mat_304e15909aa8", key_of(rk, g1, False)
    g2 = {"assembly_strategy_kind": "lbo", "assembly_layout_kind": "1c", "document_request_source": "ui", "limit_words": False, "resource_requests": [rr("en", "ulb", "mat"), rr("en", "tw", "mat")]}
    assert key_of(rk, g2, resolve=False) == key_of(rk, {k: v for k, v in g2.items() if k != "limit_words"}, resolve=False) == "en_ulb-tw_mat_d385cc530841", key_of(rk, g2, False)
    g3 = {"assembly_strategy_kind": "lbo", "document_request_source": "ui", "resource_requests": [rr("en", "ulb", "jud"), rr("en", "tn", "jud")]}
    assert key_of(rk, g3, resolve=True) == "en_ulb-tn_jud_14979c4c5aa9", key_of(rk, g3, True)
    check_properties(rk, g3)
    cases: list[dict[str, object]] = [
        {"name": "golden_test_default", "request": g1, "key": key_of(rk, g1, False)},
        {"name": "golden_ui_tw", "request": g2, "key": key_of(rk, g2, False)},
        {"name": "oracle_jud_ulb_tn", "request": g3, "key": key_of(rk, g3, True)},
    ]
    rnd = random.Random(20261125)
    for i in range(n):
        k = rnd.randint(1, 5)
        req: dict[str, object] = {
            "assembly_strategy_kind": rnd.choice(STRATEGIES),
            "resource_requests": [rr(rnd.choice(LANGS), rnd.choice(RESOURCE_TYPES), rnd.choice(BOOKS)) for _ in range(k)],
            "document_request_source": rnd.choice(["ui", "test", "biel_ui"]),
        }
        for f, d in DRAWN.items():
            if rnd.random() < 0.3:
                if f in REMOVED_OPTIONS:
                    continue  # drawn (the stream of the other fields is the one of the earlier fixture) but never sent: the platform has no such option any more
                # `limit_words` was drawn as `not True` (the earlier default): the same requests as before, so only the keys of those with Translation Words moved
                req[f] = (rnd.choice(["1c", "2c_sl_sr", "stet", None]) if f == "assembly_layout_kind" else (False if f in IGNORED_FIELDS else not d))
        for f in ("email_address", "generate_pdf", "generate_epub"):
            if rnd.random() < 0.3:
                req[f] = {"email_address": "a@b.co", "generate_pdf": rnd.random() < 0.5, "generate_epub": False}[f]
        cases.append({"name": f"random_{i:03d}", "request": req, "key": key_of(rk, req, resolve=True)})
    slice_docx = dict(g3, generate_docx=True, generate_pdf=False)
    out.write_text(json.dumps({"doc_commit": "50de21cd3bab5c6f48961da64257118f6f0ead0e", "slice_docx_key": key_of(rk, slice_docx, resolve=True), "cases": cases}, indent=1))
    print(f"{len(cases)} cases written, goldens reproduced")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
