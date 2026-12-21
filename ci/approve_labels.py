"""Approve reviewed machine drafts: move messages from draft to approved in the catalog (docs/L10N.md, "Approving a reviewed sheet").

The product process: native-speaker reviewers fill a review sheet (a `.csv`: message id, where it appears, English source, machine draft, notes for reviewer, approve?,
and the optional column `corrected text`); the product owner collects the sheets and decides; this script then moves the approved rows of a sheet from the language's drafts
to its approved text, in one safe step. Nothing else changes: the platform picks the approved text up by itself (`crates/doc-l10n/build.rs` lists the approved catalogs from
the directories, so no Rust file is edited).

    python ci/approve_labels.py SHEET.csv [--lang CODE]     dry run (the default): print exactly what would change, and the counts; write nothing
    python ci/approve_labels.py SHEET.csv [--lang CODE] --apply   write it
    python ci/approve_labels.py --status                    per language: approved and draft messages, and what approving the rest would unlock

`--lang` defaults to the name of the sheet file (`es-419.csv`, `web/es-419.csv`). `--catalog DIR` points at another `crates/doc-l10n/catalog` (the tests use a fixture).

**The marker.** A row is approved when its `approve?` cell holds `yes` (any case, spaces ignored). `no` and an empty cell leave the message a draft. Any other word is left
a draft too and is listed as not understood. **A corrected text.** When the sheet has the column `corrected text` and the cell of an approved row is not empty, that text
becomes the approved text instead of the draft; otherwise the draft is. The text is taken exactly as the cell holds it, the spaces at its ends included (the list separator
is a comma and a space); a cell that holds only white space is an empty cell. A corrected text whose white space at its ends is not that of the English is approved as
written and named in a warning, so that a space typed by accident, or a space a spreadsheet removed, is seen before `--apply`. (The older instruction "Better: ..." in the notes column is not read: a row with `no` and a
better wording is listed so the product owner can move the wording to `corrected text` and the answer to `yes` after the reviewer agrees.)

**Messages.** A row's id is a document label (`catalog/en.json`) or a web message (`catalog/web/<area>/en.json`; the area is the id's own). Approving a label writes it to
`catalog/<lang>.json` and `catalog/<lang>.states.json` (state `approved`, the hash of the English text it was made from), and removes it from `catalog/draft/<lang>.json`
and its states file; a language with no approved catalog yet gets the files. The same for a web message with `catalog/web/<area>/...`.

**It refuses, with a message and no change at all** (the whole sheet is checked first; one bad row stops everything): a language it does not know; an id that is not a
message, or not in the language's drafts (an id already approved with the same text is a no-op, so a second apply changes nothing); a draft whose recorded English hash is
no longer the English now (stale); a sheet whose English-source or machine-draft cell is not what the catalog has (a sheet made from other text); a row of the review
mode's file that was answered for other English or another draft than the catalog has now (the notes cell of such a row ends with `Answered for: English <hash>, draft <hash>`,
the hashes of the two texts the reviewer saw; docs/REVIEW-MODE.md); a text whose
placeholders (the variable of a plural or a select included) are not the English placeholders; unbalanced braces or an ICU syntax error; one of the seven Bible version
names (`ayt tbi nav blv bpb f10 cuv`: their message ids, their names, or the code as a word in a text); text that looks like a Bible reference. Nothing is written for the
reviewer: no name, no date and no note of the sheet ever reaches a file.

No third-party packages; mypy --strict clean, no typing.Any.
"""

from __future__ import annotations

import argparse
import csv
import difflib
import hashlib
import io
import json
import os
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

CATALOG = Path(__file__).resolve().parents[1] / "crates" / "doc-l10n" / "catalog"

#: The seven Bible version names that are never drafted and never approved (store.rs `NEVER_DRAFTED`; docs/L10N.md, "What is machine-drafted").
BIBLE_CODES = ("ayt", "tbi", "nav", "blv", "bpb", "f10", "cuv")
BIBLE_IDS = frozenset(f"doc_resource_name_{c}" for c in BIBLE_CODES)

#: The four notes that sit inside a column of a Passages or STET document (note.rs `COLUMN_NOTE_IDS`).
COLUMN_NOTE_IDS = ("common_bridge_note", "common_verse_missing_note", "common_no_passage_text", "common_stet_no_verse_text")

#: The id prefixes of the label groups (labeler.rs `Group::prefixes`): a group is read whole or not at all.
GROUPS: dict[str, tuple[str, ...]] = {"DOC": ("doc_", "common_list_separator"), "Passages": ("passages_", "common_bridge_note"), "STET": ("stet_",)}

#: The other drafted notes, read one by one outside every group.
OTHER_NOTE_PREFIXES = ("common_tw_link_out", "common_source_note_")

#: Four web buttons that name Bible books: a machine renders the book names, so the reviewer should have used the names the Bible of the language uses.
BOOK_NAME_IDS = frozenset(f"passages_add_ot_rg{n}" for n in range(1, 5))

#: The two web messages that put a language in the language picker.
PICKER_IDS = ("common_language_name", "common_language_english_name")

REFUSED = 2


def source_hash(text: str) -> str:
    """The first 8 hex digits of the SHA-256 of the UTF-8 text (`doc_l10n::source_hash`, as the gen_*_states scripts)."""
    return hashlib.sha256(text.encode("utf-8")).hexdigest()[:8]


def render(data: dict[str, str] | dict[str, dict[str, str]]) -> str:
    """The exact bytes of a catalog file: two-space indent, no ASCII escapes, a final newline (the key order is the dict's)."""
    return json.dumps(data, ensure_ascii=False, indent=2) + "\n"


# ---------------------------------------------------------------- ICU messages


class IcuError(Exception):
    """A message that is not valid ICU MessageFormat (the reason is the text)."""


def placeholders(text: str) -> frozenset[str]:
    """The names a message uses: arguments, numbers, dates, and the variable of a plural or a select, and those inside their branches (message.rs `collect`).

    Raises IcuError for unbalanced braces and the other syntax errors a message can have. Apostrophes follow ICU: `''` is one apostrophe, and a quote that starts at an
    apostrophe before `{` or `}` runs to the next single apostrophe.
    """
    names: set[str] = set()
    end = _parse(text, 0, names, nested=False)
    if end != len(text):
        raise IcuError("a closing brace `}` has no opening brace")
    return frozenset(names)


def _parse(text: str, i: int, names: set[str], nested: bool) -> int:
    """Parse literal text and arguments from `i`; stops at an unmatched `}` when `nested` (its index is returned) or at the end."""
    n = len(text)
    while i < n:
        c = text[i]
        if c == "'":
            if text.startswith("''", i):
                i += 2
            elif i + 1 < n and text[i + 1] in "{}":
                close = text.find("'", i + 1)
                while close != -1 and text.startswith("''", close):
                    close = text.find("'", close + 2)
                if close == -1:
                    i = n
                else:
                    i = close + 1
            else:
                i += 1
        elif c == "{":
            i = _argument(text, i + 1, names)
        elif c == "}":
            if nested:
                return i
            raise IcuError("a closing brace `}` has no opening brace")
        else:
            i += 1
    if nested:
        raise IcuError("an opening brace `{` is not closed")
    return i


_NAME = re.compile(r"[^\s{},']+")


def _argument(text: str, i: int, names: set[str]) -> int:
    """Parse one argument whose `{` is just before `i`; returns the index after its `}`."""
    n = len(text)
    m = _NAME.match(text, _skip_space(text, i))
    if m is None:
        raise IcuError("a `{` is not followed by a name")
    names.add(m.group())
    i = _skip_space(text, m.end())
    if i >= n:
        raise IcuError("an opening brace `{` is not closed")
    if text[i] == "}":
        return i + 1
    if text[i] != ",":
        raise IcuError(f"after the name `{m.group()}` comes `{text[i]}` where `,` or `}}` is expected")
    t = _NAME.match(text, _skip_space(text, i + 1))
    if t is None:
        raise IcuError(f"`{{{m.group()},` has no type")
    kind = t.group()
    i = _skip_space(text, t.end())
    if i >= n:
        raise IcuError("an opening brace `{` is not closed")
    if text[i] == "}":
        if kind in ("plural", "select", "selectordinal"):
            raise IcuError(f"`{{{m.group()}, {kind}}}` has no branches")
        return i + 1
    if text[i] != ",":
        raise IcuError(f"after the type `{kind}` comes `{text[i]}` where `,` or `}}` is expected")
    i += 1
    if kind not in ("plural", "select", "selectordinal"):
        close = text.find("}", i)
        if close == -1:
            raise IcuError("an opening brace `{` is not closed")
        return close + 1
    # the branches: `offset:N`, then `key {message}` pairs, `other` required
    i = _skip_space(text, i)
    off = re.compile(r"offset:\s*\d+").match(text, i)
    if off is not None:
        i = _skip_space(text, off.end())
    seen: list[str] = []
    while True:
        i = _skip_space(text, i)
        if i >= n:
            raise IcuError("an opening brace `{` is not closed")
        if text[i] == "}":
            break
        key = re.compile(r"[^\s{}]+").match(text, i)
        if key is None:
            raise IcuError(f"a branch of `{m.group()}` has no name")
        i = _skip_space(text, key.end())
        if i >= n or text[i] != "{":
            raise IcuError(f"the branch `{key.group()}` of `{m.group()}` has no `{{`")
        i = _parse(text, i + 1, names, nested=True)
        i += 1  # the closing brace of the branch
        seen.append(key.group())
    if "other" not in seen:
        raise IcuError(f"`{{{m.group()}, {kind}}}` has no `other` branch")
    return i + 1


def _skip_space(text: str, i: int) -> int:
    while i < len(text) and text[i].isspace():
        i += 1
    return i


# ---------------------------------------------------------------- the catalog


def read_flat(path: Path) -> dict[str, str]:
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise SystemExit(f"{path}: not a JSON object")
    out: dict[str, str] = {}
    for key, value in data.items():
        if not isinstance(key, str) or not isinstance(value, str):
            raise SystemExit(f"{path}: `{key}` is not a string")
        out[key] = value
    return out


def read_states(path: Path) -> dict[str, dict[str, str]]:
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise SystemExit(f"{path}: not a JSON object")
    out: dict[str, dict[str, str]] = {}
    for key, value in data.items():
        if not isinstance(value, dict) or not all(isinstance(k, str) and isinstance(v, str) for k, v in value.items()):
            raise SystemExit(f"{path}: `{key}` is not an object of strings")
        out[str(key)] = {str(k): str(v) for k, v in value.items()}
    return out


@dataclass
class Pair:
    """One catalog file and its states file: the messages and, for each, its state entry. `where` is the file's place under the catalog directory."""

    messages_path: Path
    states_path: Path
    messages: dict[str, str] = field(default_factory=dict)
    states: dict[str, dict[str, str]] = field(default_factory=dict)
    existed: bool = False

    @staticmethod
    def load(messages_path: Path, states_path: Path) -> Pair:
        if messages_path.is_file() and states_path.is_file():
            return Pair(messages_path, states_path, read_flat(messages_path), read_states(states_path), existed=True)
        return Pair(messages_path, states_path)

    def copy(self) -> Pair:
        return Pair(self.messages_path, self.states_path, dict(self.messages), {k: dict(v) for k, v in self.states.items()}, self.existed)


class Tree:
    """The catalog directory, read: English, and for each language its approved and draft files (labels, and each web area)."""

    def __init__(self, catalog: Path) -> None:
        self.catalog = catalog
        self.label_en = read_flat(catalog / "en.json")
        web = catalog / "web"
        self.areas = sorted(p.name for p in web.iterdir() if p.is_dir()) if web.is_dir() else []
        self.web_en: dict[str, dict[str, str]] = {a: read_flat(web / a / "en.json") for a in self.areas}
        self.web_area_of: dict[str, str] = {i: a for a in self.areas for i in self.web_en[a]}

    # the files of a language; `kind` is "label" or the name of a web area
    def approved(self, lang: str, kind: str) -> Pair:
        base = self.catalog if kind == "label" else self.catalog / "web" / kind
        return Pair.load(base / f"{lang}.json", base / f"{lang}.states.json")

    def draft(self, lang: str, kind: str) -> Pair:
        base = (self.catalog if kind == "label" else self.catalog / "web" / kind) / "draft"
        return Pair.load(base / f"{lang}.json", base / f"{lang}.states.json")

    def english(self, kind: str) -> dict[str, str]:
        return self.label_en if kind == "label" else self.web_en[kind]

    def kinds(self) -> list[str]:
        return ["label", *self.areas]

    def languages(self) -> list[str]:
        """Every language with an approved or a draft catalog of either kind (a draft without its states file does not count: nothing reads it)."""
        found: set[str] = set()
        for kind in self.kinds():
            base = self.catalog if kind == "label" else self.catalog / "web" / kind
            for d in (base, base / "draft"):
                if d.is_dir():
                    found.update(p.name[: -len(".states.json")] for p in d.glob("*.states.json"))
        return sorted(found)

    def label_group(self, prefixes: tuple[str, ...]) -> list[str]:
        return [i for i in self.label_en if i.startswith(prefixes) and i not in BIBLE_IDS]


# ---------------------------------------------------------------- the sheet


@dataclass
class Row:
    line: int
    id: str
    answer: str
    english: str | None
    draft: str | None
    corrected: str
    notes: str
    #: the hashes of the English and of the draft the reviewer answered for, when the notes cell carries them (the file the review mode writes)
    answered_for: tuple[str, str] | None = None


def _key(header: str) -> str:
    return " ".join(header.replace("﻿", "").strip().casefold().split())


#: What the review mode writes last in the notes cell of a row with an answer (frontend-kit/src/review/sheet.ts `NOTE_ANSWERED_FOR`): the hashes of the text the answer was given for.
ANSWERED_FOR = re.compile(r"Answered for: English ([0-9a-f]{8}), draft ([0-9a-f]{8})\s*$")


def read_sheet(path: Path) -> tuple[list[Row], list[str]]:
    """The rows of a sheet and the problems that make it unreadable. Columns are found by their heading (`message id`, `english source`, `machine draft`, `approve?`,
    `corrected text`, `notes for reviewer`), in any order; `corrected text` is optional, so a sheet made before it existed reads as before."""
    try:
        text = path.read_bytes().decode("utf-8-sig")
    except (OSError, UnicodeDecodeError) as e:
        return [], [f"{path}: cannot read the sheet as UTF-8 text: {e}"]
    reader = csv.reader(io.StringIO(text, newline=""))
    rows = list(reader)
    if not rows:
        return [], [f"{path}: the sheet is empty"]
    heads = [_key(h) for h in rows[0]]
    for needed in ("message id", "approve?"):
        if needed not in heads:
            return [], [f"{path}: the sheet has no `{needed}` column (the first row must be the headings of the review sheet)"]
    col = {h: n for n, h in enumerate(heads)}

    def cell(r: list[str], name: str) -> str | None:
        n = col.get(name)
        if n is None or n >= len(r):
            return None
        return r[n]

    out: list[Row] = []
    for number, r in enumerate(rows[1:], start=2):
        if not any(c.strip() for c in r):
            continue
        rid = (cell(r, "message id") or "").strip()
        notes = (cell(r, "notes for reviewer") or "").strip()
        # exactly as written: the spaces at the ends of a corrected text are part of it (a list separator is `, `); only a cell with nothing but white space is no correction
        corrected = cell(r, "corrected text") or ""
        if not corrected.strip():
            corrected = ""
        answered = ANSWERED_FOR.search(notes)
        out.append(Row(number, rid, (cell(r, "approve?") or "").strip(), cell(r, "english source"), cell(r, "machine draft"), corrected, notes, (answered.group(1), answered.group(2)) if answered else None))
    return out, []


def same_text(a: str, b: str) -> bool:
    """Equal as a spreadsheet may have saved them: line ends and the spaces around the text are not compared."""
    return a.replace("\r\n", "\n").replace("\r", "\n").strip() == b.replace("\r\n", "\n").replace("\r", "\n").strip()


# ---------------------------------------------------------------- the plan

BIBLE_REFERENCE = re.compile(r"\d+\s*:\s*\d+")
CONTROL = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")


@dataclass
class Approval:
    """One message that will be moved."""

    kind: str  # "label" or the web area
    id: str
    text: str
    corrected: bool
    draft_text: str


@dataclass
class Plan:
    lang: str
    approvals: list[Approval] = field(default_factory=list)
    already: list[tuple[str, str]] = field(default_factory=list)
    skipped: list[str] = field(default_factory=list)
    unclear: list[str] = field(default_factory=list)
    wants_better: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    errors: list[str] = field(default_factory=list)
    #: path -> new content (None: delete the file)
    changes: dict[Path, str | None] = field(default_factory=dict)
    #: path -> what it held before (None: it did not exist)
    before: dict[Path, str | None] = field(default_factory=dict)
    created_catalogs: list[str] = field(default_factory=list)
    rows_read: int = 0


def end_spaces(text: str) -> tuple[str, str]:
    """The white space a text begins with and the white space it ends with."""
    return text[: len(text) - len(text.lstrip())], text[len(text.rstrip()) :]


def bible_name_problem(text: str, english: dict[str, str]) -> str | None:
    """A message that names one of the seven Bible versions (their title as the catalog has it, or the code as a word) is refused."""
    low = text.casefold()
    for code in BIBLE_CODES:
        if re.search(rf"(?<![\w]){re.escape(code)}(?![\w])", low):
            return f"it names the Bible version `{code}`: the seven Bible version names are not translated or approved here"
        title = english.get(f"doc_resource_name_{code}")
        if title and len(title) >= 3 and title.casefold() in low:
            return f"it contains the name of the Bible version `{code}` (\"{title}\"): the seven Bible version names are not translated or approved here"
    return None


def check_text(text: str, english: str, label: str, tree: Tree) -> list[str]:
    """The problems of a text about to be approved, against the English it translates (empty when none)."""
    problems: list[str] = []
    if not text.strip():
        return [f"{label}: the text is empty"]
    if CONTROL.search(text):
        problems.append(f"{label}: the text has a control character")
    try:
        have = placeholders(text)
    except IcuError as e:
        return [*problems, f"{label}: the text is not a valid message: {e}: {text!r}"]
    try:
        want = placeholders(english)
    except IcuError as e:  # the English itself is broken: nothing can be checked against it
        return [*problems, f"{label}: the English text is not a valid message ({e}); nothing is approved against it"]
    if have != want:
        gone = sorted(want - have)
        extra = sorted(have - want)
        detail = "; ".join(x for x in ((f"missing {', '.join('{' + g + '}' for g in gone)}") if gone else "", (f"not in the English: {', '.join('{' + g + '}' for g in extra)}") if extra else "") if x)
        problems.append(f"{label}: the placeholders are not the English ones ({detail}): {text!r}")
    named = bible_name_problem(text, tree.label_en)
    if named is not None:
        problems.append(f"{label}: {named}")
    reference = BIBLE_REFERENCE.search(text)
    if reference is not None and not BIBLE_REFERENCE.search(english):
        problems.append(f"{label}: the text looks like a Bible reference or verse ({reference.group()!r}); Bible text is never part of the catalog")
    return problems


def build_plan(tree: Tree, lang: str, rows: list[Row]) -> Plan:
    plan = Plan(lang)
    plan.rows_read = len(rows)
    if lang not in tree.languages():
        plan.errors.append(f"language `{lang}` is not known: it has no approved or draft catalog here (known: {', '.join(tree.languages())})")
        return plan
    # per kind: approved and draft pairs, loaded once, edited in memory
    approved = {k: tree.approved(lang, k) for k in tree.kinds()}
    drafts = {k: tree.draft(lang, k) for k in tree.kinds()}
    originals = {("approved", k): approved[k].copy() for k in tree.kinds()} | {("draft", k): drafts[k].copy() for k in tree.kinds()}
    seen: dict[str, int] = {}
    for row in rows:
        where = f"line {row.line}"
        answer = row.answer.casefold()
        if answer in ("", "no"):
            if row.id and answer == "no" and (row.notes.lower().startswith("better:") or row.corrected):
                plan.wants_better.append(row.id)
            plan.skipped.append(row.id)
            continue
        if answer != "yes":
            plan.unclear.append(f"{row.id or where}: `{row.answer}`")
            plan.skipped.append(row.id)
            continue
        if not row.id:
            plan.errors.append(f"{where}: a row marked yes has no message id")
            continue
        label = f"{row.id} ({where})"
        if row.id in seen:
            plan.errors.append(f"{label}: the id is in the sheet twice (line {seen[row.id]} too)")
            continue
        seen[row.id] = row.line
        if row.id in BIBLE_IDS:
            plan.errors.append(f"{label}: one of the seven Bible version names; it is never translated or approved")
            continue
        if row.id in tree.label_en:
            kind = "label"
        elif row.id in tree.web_area_of:
            kind = tree.web_area_of[row.id]
        else:
            plan.errors.append(f"{label}: not a message of the platform (it is in no English catalog)")
            continue
        english = tree.english(kind)[row.id]
        d, a = drafts[kind], approved[kind]
        target = row.corrected if row.corrected else None
        if row.id not in d.messages:
            if row.id in a.messages:
                shown = target if target is not None else (row.draft if row.draft is not None else "")
                if row.draft is not None or target is not None:
                    if same_text(a.messages[row.id], shown):
                        plan.already.append((kind, row.id))
                        continue
                    plan.errors.append(f"{label}: already approved in {lang} with other text ({a.messages[row.id]!r}); the script does not replace approved text, edit it by hand")
                else:
                    plan.errors.append(f"{label}: already approved in {lang}; the sheet gives no text to compare with")
                continue
            plan.errors.append(f"{label}: not in the drafts of {lang} (no draft of it exists, so there is nothing to approve)")
            continue
        entry = d.states.get(row.id)
        if entry is None or entry.get("state") != "draft":
            plan.errors.append(f"{label}: the draft's states entry is missing or is not `draft`")
            continue
        if entry.get("en") != source_hash(english):
            plan.errors.append(f"{label}: stale: the draft was made from other English text (recorded {entry.get('en')}, the English now hashes {source_hash(english)}); redraft it and issue a new sheet")
            continue
        if row.english is not None and row.english.strip() and not same_text(row.english, english):
            plan.errors.append(f"{label}: the sheet's English source is not the English now ({row.english.strip()!r} against {english!r}); the sheet is out of date")
            continue
        draft_text = d.messages[row.id]
        if target is None and row.draft is not None and row.draft.strip() and not same_text(row.draft, draft_text):
            plan.errors.append(f"{label}: the sheet's machine draft is not the draft in the catalog ({row.draft.strip()!r} against {draft_text!r}); the reviewer did not see this text")
            continue
        now = (source_hash(english), source_hash(draft_text))
        if row.answered_for is not None and row.answered_for != now:
            plan.errors.append(f"{label}: the answer was given for other text than the catalog has now (the file says English {row.answered_for[0]}, draft {row.answered_for[1]}; the catalog has English {now[0]}, draft {now[1]}); the reviewer did not see this text")
            continue
        text = target if target is not None else draft_text
        problems = check_text(text, english, label, tree)
        if problems:
            plan.errors.extend(problems)
            continue
        plan.approvals.append(Approval(kind, row.id, text, target is not None and target != draft_text, draft_text))
        if target is not None and end_spaces(target) != end_spaces(english):
            plan.warnings.append(f"{row.id}: the corrected text does not begin and end with the same white space as the English (English {english!r}, corrected {target!r}); it is approved exactly as written, so check that its spaces are meant")
        if row.id in BOOK_NAME_IDS:
            plan.warnings.append(f"{row.id}: names Bible books; check that the reviewer used the book names of the language's own Bible")
        a.messages[row.id] = text
        a.states[row.id] = {"state": "approved", "en": source_hash(english)}
        del d.messages[row.id]
        del d.states[row.id]
    if plan.errors:
        return plan
    # compose the files: only a pair that changed is written
    web_empty_everywhere = all(not drafts[k].messages for k in tree.areas)
    web_had_drafts = any(originals[("draft", k)].existed for k in tree.areas)
    for k in tree.kinds():
        a, d = approved[k], drafts[k]
        if a.messages != originals[("approved", k)].messages or a.states != originals[("approved", k)].states:
            ordered = _ordered(originals[("approved", k)].messages, a.messages)
            plan.changes[a.messages_path] = render(ordered)
            plan.changes[a.states_path] = render({i: a.states[i] for i in ordered})
            if not a.existed:
                plan.created_catalogs.append(str(a.messages_path.relative_to(tree.catalog)))
        if d.messages != originals[("draft", k)].messages:
            drop = not d.messages if k == "label" else (web_empty_everywhere and web_had_drafts)
            if drop:
                plan.changes[d.messages_path] = None
                plan.changes[d.states_path] = None
            else:
                plan.changes[d.messages_path] = render(d.messages)
                plan.changes[d.states_path] = render(d.states)
    if not plan.approvals and not plan.changes:
        return plan
    # the web drafts of a language must stay in every area (build.rs): when some are emptied and not all, the empty files stay as `{}`
    for path in list(plan.changes):
        plan.before[path] = path.read_text(encoding="utf-8") if path.is_file() else None
    return plan


def _ordered(old: dict[str, str], new: dict[str, str]) -> dict[str, str]:
    """The existing messages in their order, then the new ones sorted by id."""
    out = {i: new[i] for i in old if i in new}
    for i in sorted(new):
        if i not in out:
            out[i] = new[i]
    return out


def write_plan(plan: Plan) -> None:
    """Write every file of the plan (each through a temporary file in the same folder, then a rename), then delete the files to delete."""
    for path, content in plan.changes.items():
        if content is None:
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        tmp = path.with_name(path.name + ".approve-tmp")
        tmp.write_text(content, encoding="utf-8")
        os.replace(tmp, path)
    for path, content in plan.changes.items():
        if content is None and path.exists():
            path.unlink()


def show_plan(plan: Plan, tree: Tree, sheet: Path, apply: bool, diff: bool) -> str:
    out: list[str] = []
    out.append(f"approve_labels: {sheet.name}, language {plan.lang} ({'APPLY' if apply else 'dry run: nothing is written; add --apply to write'})")
    out.append(f"rows read: {plan.rows_read}; approved (yes): {len(plan.approvals) + len(plan.already)}; left as draft: {len(plan.skipped)}")
    if plan.unclear:
        out.append(f"not understood in the approve? column, left as draft ({len(plan.unclear)}): {'; '.join(plan.unclear)}")
    if plan.wants_better:
        out.append(f"answered `no` with a better wording, left as draft ({len(plan.wants_better)}): {', '.join(plan.wants_better)} (to approve the better wording, put it in `corrected text` and answer yes)")
    for w in plan.warnings:
        out.append(f"warning: {w}")
    out.append("")
    for ap in plan.approvals:
        area = "label" if ap.kind == "label" else f"web/{ap.kind}"
        english = tree.english(ap.kind)[ap.id]
        out.append(f"APPROVE {area} {ap.id}  [{'corrected text' if ap.corrected else 'the draft as it is'}]")
        out.append(f"    English : {english}")
        if ap.corrected:
            out.append(f"    draft   : {ap.draft_text}")
        out.append(f"    approved: {ap.text}")
    for kind, mid in plan.already:
        out.append(f"already approved with this text, no change: {'label' if kind == 'label' else 'web/' + kind} {mid}")
    out.append("")
    labels = [a for a in plan.approvals if a.kind == "label"]
    web = [a for a in plan.approvals if a.kind != "label"]
    out.append("files:")
    if not plan.changes:
        out.append("    (none: nothing to change)")
    for path in sorted(plan.changes):
        rel = path.relative_to(tree.catalog)
        verb = "delete" if plan.changes[path] is None else ("create" if plan.before.get(path) is None else "write ")
        out.append(f"    {verb} catalog/{rel}")
    if plan.created_catalogs:
        out.append(f"new approved catalog for {plan.lang}: {', '.join(plan.created_catalogs)} (registration: none to edit; crates/doc-l10n/build.rs lists approved catalogs from the directories)")
    out.append("")
    out.append(f"counts: {len(labels)} label message(s) and {len(web)} web message(s) move from draft to approved; {sum(1 for a in plan.approvals if a.corrected)} of them with the reviewer's corrected text")
    if labels:
        out.append(_cache_note(plan.lang, tree, labels))
    if diff and plan.changes:
        out.append("")
        out.append("diff:")
        for path in sorted(plan.changes):
            old = plan.before.get(path)
            new = plan.changes[path]
            shown = f"catalog/{path.relative_to(tree.catalog)}"
            lines = difflib.unified_diff((old or "").splitlines(), (new or "").splitlines(), fromfile=f"a/{shown}" if old is not None else "/dev/null", tofile=f"b/{shown}" if new is not None else "/dev/null", lineterm="", n=1)
            out.extend(lines)
    if not apply and plan.changes:
        out.append("")
        out.append("dry run: nothing was written. To write it, run the same command with --apply.")
    return "\n".join(out)


def _cache_note(lang: str, tree: Tree, labels: list[Approval]) -> str:
    ids = {a.id for a in labels}
    have = tree.approved(lang, "label").messages
    parts: list[str] = []
    notes = sorted(ids & set(COLUMN_NOTE_IDS + ("common_tw_link_out",)))
    if notes:
        parts.append(f"a Passages or STET document with a column in {lang} gets the notes' own cache suffix `_n<8 hex>` (it follows the language and the text of each note; it changes once now, and when a note's text changes)")
    for group, prefixes in GROUPS.items():
        want = tree.label_group(prefixes)
        if group == "STET" or not set(want) & ids:
            continue
        complete_now = all(i in have or i in ids for i in want)
        complete_before = all(i in have for i in want)
        if complete_now and not complete_before:
            parts.append(f"the {group} label group of {lang} becomes complete: its label set version (the `_l<8 hex>` part of the cache key of every {group} document that uses {lang}) changes once, from English to the approved set")
        elif not complete_now:
            parts.append(f"the {group} label group of {lang} is still incomplete: no cache key of {group} documents changes yet")
    return "cache keys: " + "; ".join(parts) if parts else f"cache keys: no label set of {lang} changes (these messages are in no group)"


# ---------------------------------------------------------------- status


def status(tree: Tree) -> str:
    langs = tree.languages()
    out: list[str] = []
    total = {"la": 0, "ld": 0, "wa": 0, "wd": 0}
    out.append(f"approval status of {tree.catalog}")
    out.append("label = document labels and notes; web = web-page messages; approved / draft; the groups are read whole (labeler.rs), the notes one by one")
    out.append("")
    for lang in langs:
        la = tree.approved(lang, "label")
        ld = tree.draft(lang, "label")
        web_a = {k: tree.approved(lang, k) for k in tree.areas}
        web_d = {k: tree.draft(lang, k) for k in tree.areas}
        n_la, n_ld = len(la.messages), len(ld.messages)
        n_wa = sum(len(p.messages) for p in web_a.values())
        n_wd = sum(len(p.messages) for p in web_d.values())
        for key, v in (("la", n_la), ("ld", n_ld), ("wa", n_wa), ("wd", n_wd)):
            total[key] += v
        stet = tree.label_group(GROUPS["STET"])
        tier = "Tier 1 (STET labels approved)" if stet and all(i in la.messages for i in stet) else "Tier 2 (no approved STET labels)"
        out.append(f"{lang:8} {tier}")
        out.append(f"    labels: {n_la} approved / {n_ld} draft    web: {n_wa} approved / {n_wd} draft")
        notes_left = [i for i in COLUMN_NOTE_IDS if i not in la.messages]
        out.append(f"    the 4 column notes: {len(COLUMN_NOTE_IDS) - len(notes_left)}/4 approved" + (f" (left: {', '.join(notes_left)})" if notes_left else ""))
        groups_text: list[str] = []
        for group, prefixes in GROUPS.items():
            ids = tree.label_group(prefixes)
            done = sum(1 for i in ids if i in la.messages)
            groups_text.append(f"{group} {done}/{len(ids)}")
        out.append("    label groups approved: " + ", ".join(groups_text))
        # what approving the rest would unlock
        unlock: list[str] = []
        if notes_left:
            unlock.append(f"approving the {len(notes_left)} remaining note(s) makes every note in a Passages or STET column of {lang} approved text")
        pas = [i for i in tree.label_group(GROUPS["Passages"]) if i not in la.messages]
        if pas:
            extra = [i for i in pas if i not in notes_left]
            unlock.append(f"approving {len(pas)} more Passages row(s) ({len(extra)} beyond the notes) completes the Passages label group" if notes_left else f"approving the {len(pas)} remaining Passages row(s) completes the Passages label group")
        doc = [i for i in tree.label_group(GROUPS["DOC"]) if i not in la.messages]
        if doc:
            unlock.append(f"approving the {len(doc)} remaining DOC row(s) completes the DOC label group")
        other = [i for i in ld.messages if i.startswith(OTHER_NOTE_PREFIXES)]
        if other:
            unlock.append(f"{len(other)} other note(s) (Translation Words link, source notes) are read one by one")
        left_stet = [i for i in tree.label_group(GROUPS["STET"]) if i not in la.messages]
        if left_stet:
            unlock.append(f"no draft of the {len(left_stet)} STET label(s): a STET document keeps its English header and column titles in {lang}")
        picker_ok = all(i in web_a["common"].messages for i in PICKER_IDS) if "common" in web_a else False
        if n_wd:
            unlock.append(f"{n_wd} web message(s) are draft" + ("; the language is in the web picker" if picker_ok else f"; approving {' and '.join(PICKER_IDS)} puts the language in the web picker"))
        for u in unlock:
            out.append(f"    unlocks: {u}")
        out.append("")
    out.append(f"total over {len(langs)} languages: labels {total['la']} approved / {total['ld']} draft; web {total['wa']} approved / {total['wd']} draft")
    return "\n".join(out)


# ---------------------------------------------------------------- command line


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="approve_labels.py", description="Move the approved rows of a reviewed sheet from the machine drafts to the approved catalog (dry run unless --apply).")
    parser.add_argument("sheet", nargs="?", type=Path, help="the reviewed sheet (.csv)")
    parser.add_argument("--lang", help="the language of the sheet (default: the sheet's file name without .csv)")
    parser.add_argument("--apply", action="store_true", help="write the change (without it nothing is written)")
    parser.add_argument("--status", action="store_true", help="print per language how many messages are approved and draft, and what approving the rest unlocks")
    parser.add_argument("--catalog", type=Path, default=CATALOG, help="the catalog directory (default: crates/doc-l10n/catalog)")
    parser.add_argument("--no-diff", action="store_true", help="do not print the diff of each file in the dry run")
    args = parser.parse_args(argv)
    tree = Tree(args.catalog)
    if args.status:
        if args.sheet is not None or args.apply:
            parser.error("--status takes no sheet and no --apply")
        print(status(tree))
        return 0
    if args.sheet is None:
        parser.error("give the reviewed sheet (or --status)")
    lang = args.lang if args.lang else args.sheet.stem
    rows, problems = read_sheet(args.sheet)
    if problems:
        print("REFUSED: nothing was changed.")
        for p in problems:
            print(f"  - {p}")
        return REFUSED
    plan = build_plan(tree, lang, rows)
    if plan.errors:
        print(f"REFUSED: nothing was changed. {len(plan.errors)} problem(s) in {args.sheet.name} for {lang}:")
        for e in plan.errors:
            print(f"  - {e}")
        return REFUSED
    print(show_plan(plan, tree, args.sheet, args.apply, diff=not args.apply and not args.no_diff))
    if args.apply:
        write_plan(plan)
        print("")
        print(f"done: {len(plan.approvals)} message(s) approved for {lang}. Next: run `python ci/gen_label_states.py` and `python ci/gen_web_states.py` (both must exit 0), `cargo test -p doc-l10n`, and commit.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
